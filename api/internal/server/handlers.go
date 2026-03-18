package server

import (
	"encoding/json"
	"net/http"
	"strings"

	"github.com/blingsec/vault/api/internal/audit"
	"github.com/blingsec/vault/api/internal/daemon"
	"github.com/blingsec/vault/api/internal/middleware"
	"github.com/gin-gonic/gin"
	"github.com/google/uuid"
)

// handleLogin 处理登录
// - local 模式：只需 passphrase（解锁 vault 后生成 JWT）
// - server 模式：需要 username + password（系统登录），返回含 daemon_token 的 JWT
func (s *Server) handleLogin(c *gin.Context) {
	if s.serverMode {
		s.handleServerLogin(c)
		return
	}
	s.handleLocalLogin(c)
}

// handleLocalLogin local 模式登录（只需主密码）
func (s *Server) handleLocalLogin(c *gin.Context) {
	var req struct {
		Passphrase string `json:"passphrase" binding:"required"`
		TOTPCode   string `json:"totp_code"`
	}

	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}

	// 先通过 Daemon 解锁保险库来验证密码
	if err := s.daemonClient.UnlockVault(req.Passphrase); err != nil {
		audit.GetStore().Record(&audit.Event{
			Action: "login",
			Status: "failed",
			IP:     c.ClientIP(),
		})
		c.JSON(http.StatusUnauthorized, gin.H{"error": "密码错误或保险库未初始化"})
		return
	}

	// 密码验证通过，生成 session token
	sessionID := uuid.New().String()
	token, err := middleware.GenerateToken(sessionID)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": "failed to generate token"})
		return
	}

	audit.GetStore().Record(&audit.Event{
		Action:    "login",
		Status:    "success",
		IP:        c.ClientIP(),
		SessionID: sessionID,
	})

	c.JSON(http.StatusOK, gin.H{
		"token":      token,
		"session_id": sessionID,
		"mode":       "local",
	})
}

// handleServerLogin server 模式登录（username + password → 获取 daemon token → JWT）
func (s *Server) handleServerLogin(c *gin.Context) {
	var req struct {
		Username string `json:"username" binding:"required"`
		Password string `json:"password" binding:"required"`
	}

	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}

	// 调用 daemon 系统登录，获取 daemon session token
	loginResult, err := s.daemonClient.SystemLogin(req.Username, req.Password)
	if err != nil {
		audit.GetStore().Record(&audit.Event{
			Action: "login",
			Status: "failed",
			IP:     c.ClientIP(),
		})
		c.JSON(http.StatusUnauthorized, gin.H{"error": "Invalid username or password"})
		return
	}

	// 生成包含 daemon_token 与 is_admin 的 JWT
	sessionID := uuid.New().String()
	token, err := middleware.GenerateTokenFull(sessionID, req.Username, loginResult.Token, loginResult.IsAdmin)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": "failed to generate token"})
		return
	}

	audit.GetStore().Record(&audit.Event{
		Action:    "login",
		Status:    "success",
		IP:        c.ClientIP(),
		SessionID: sessionID,
	})

	c.JSON(http.StatusOK, gin.H{
		"token":      token,
		"session_id": sessionID,
		"username":   req.Username,
		"is_admin":   loginResult.IsAdmin,
		"mode":       "server",
	})
}

// ensureDaemonToken 在 server 模式下将当前请求的 daemon_token 设置到 client，供后续 MCP 调用使用
func (s *Server) ensureDaemonToken(c *gin.Context) {
	if s.serverMode {
		s.daemonClient.SetAPIToken(middleware.GetDaemonToken(c))
	}
}

// handleLogout 处理登出（锁定保险库并清理会话）
func (s *Server) handleLogout(c *gin.Context) {
	s.ensureDaemonToken(c)
	_ = s.daemonClient.LockVault()
	c.JSON(http.StatusOK, gin.H{
		"message": "logged out",
	})
}

// handleVerify 验证 token 是否有效，同时检查 vault 是否已解锁
func (s *Server) handleVerify(c *gin.Context) {
	var status *daemon.VaultStatus
	var err error
	if s.serverMode {
		token := middleware.GetDaemonToken(c)
		if token == "" {
			c.JSON(http.StatusUnauthorized, gin.H{"valid": false, "error": "missing daemon token"})
			return
		}
		status, err = s.daemonClient.GetVaultStatusWithToken(token)
	} else {
		status, err = s.daemonClient.GetVaultStatus()
	}
	if err != nil {
		c.JSON(http.StatusServiceUnavailable, gin.H{"valid": false, "error": "daemon unavailable"})
		return
	}
	if !status.Unlocked {
		c.JSON(http.StatusUnauthorized, gin.H{"valid": false, "error": "vault is locked"})
		return
	}
	c.JSON(http.StatusOK, gin.H{"valid": true})
}

// handleVaultStatus 获取保险库状态
func (s *Server) handleVaultStatus(c *gin.Context) {
	var status interface{}
	var err error

	if s.serverMode {
		// server 模式：尝试从 Authorization header 提取用户 token，查询该用户的 vault 状态
		userToken := s.extractUserToken(c)
		if userToken != "" {
			status, err = s.daemonClient.GetVaultStatusWithToken(userToken)
		} else {
			// 未登录时返回基础状态（initialized=false, unlocked=false）
			status = map[string]interface{}{
				"initialized": false,
				"unlocked":    false,
			}
		}
	} else {
		status, err = s.daemonClient.GetVaultStatus()
	}

	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{
			"error":   "failed to get vault status",
			"details": err.Error(),
		})
		return
	}

	// 注入运行模式，供前端切换 UI
	mode := "local"
	if s.serverMode {
		mode = "server"
	}

	var result map[string]interface{}
	if b, err2 := json.Marshal(status); err2 == nil {
		_ = json.Unmarshal(b, &result)
	}
	if result == nil {
		result = make(map[string]interface{})
	}
	result["mode"] = mode

	c.JSON(http.StatusOK, result)
}

// handleVaultInit 初始化保险库
func (s *Server) handleVaultInit(c *gin.Context) {
	var req struct {
		Passphrase string `json:"passphrase" binding:"required,min=8"`
		EnableTOTP bool   `json:"enable_totp"`
	}

	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request, passphrase must be at least 8 characters"})
		return
	}

	var initErr error
	if s.serverMode {
		// server 模式：需要注入用户的 daemon token
		userToken := s.extractUserToken(c)
		if userToken == "" {
			c.JSON(http.StatusUnauthorized, gin.H{"success": false, "error": "Authentication required"})
			return
		}
		initErr = s.daemonClient.InitVaultWithToken(userToken, req.Passphrase)
	} else {
		initErr = s.daemonClient.InitVault(req.Passphrase)
	}

	if initErr != nil {
		c.JSON(http.StatusInternalServerError, gin.H{
			"success": false,
			"error":   initErr.Error(),
		})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"success":      true,
		"message":      "vault initialized",
		"vault_path":   "~/.blingsec/vault.enc",
		"totp_enabled": req.EnableTOTP,
	})
}

// handleVaultUnlock 解锁保险库
func (s *Server) handleVaultUnlock(c *gin.Context) {
	var req struct {
		Passphrase string `json:"passphrase" binding:"required"`
		TOTPCode   string `json:"totp_code"`
	}

	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}

	var unlockErr error
	if s.serverMode {
		// server 模式：需要注入用户的 daemon token
		userToken := s.extractUserToken(c)
		if userToken == "" {
			c.JSON(http.StatusUnauthorized, gin.H{"success": false, "error": "Authentication required"})
			return
		}
		unlockErr = s.daemonClient.UnlockVaultWithToken(userToken, req.Passphrase)
	} else {
		unlockErr = s.daemonClient.UnlockVault(req.Passphrase)
	}

	if unlockErr != nil {
		c.JSON(http.StatusUnauthorized, gin.H{
			"success": false,
			"error":   unlockErr.Error(),
		})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"success": true,
		"message": "vault unlocked",
	})
}

// handleVaultLock 锁定保险库
func (s *Server) handleVaultLock(c *gin.Context) {
	s.ensureDaemonToken(c)
	if err := s.daemonClient.LockVault(); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{
			"success": false,
			"error":   err.Error(),
		})
		return
	}
	audit.GetStore().Record(&audit.Event{
		Action: "vault_lock", Status: "success", IP: c.ClientIP(),
		SessionID: middleware.GetSessionID(c),
	})
	c.JSON(http.StatusOK, gin.H{
		"success": true,
		"message": "vault locked",
	})
}

// handleSharedVaultStatus 团队公用保险库状态（仅 server 模式，仅管理员）
func (s *Server) handleSharedVaultStatus(c *gin.Context) {
	if !s.serverMode {
		c.JSON(http.StatusNotFound, gin.H{"error": "shared vault only in server mode"})
		return
	}
	if !middleware.GetIsAdmin(c) {
		c.JSON(http.StatusForbidden, gin.H{"error": "only admin can access shared vault"})
		return
	}
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "authentication required"})
		return
	}
	status, err := s.daemonClient.SharedVaultStatus(userToken)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	c.JSON(http.StatusOK, status)
}

// handleSharedVaultInit 初始化团队公用保险库（仅管理员）
func (s *Server) handleSharedVaultInit(c *gin.Context) {
	if !s.serverMode {
		c.JSON(http.StatusNotFound, gin.H{"error": "shared vault only in server mode"})
		return
	}
	if !middleware.GetIsAdmin(c) {
		c.JSON(http.StatusForbidden, gin.H{"error": "only admin can initialize shared vault"})
		return
	}
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "authentication required"})
		return
	}
	var req struct {
		Passphrase string `json:"passphrase" binding:"required,min=8"`
	}
	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "passphrase required, at least 8 characters"})
		return
	}
	if err := s.daemonClient.InitSharedVault(userToken, req.Passphrase); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	c.JSON(http.StatusOK, gin.H{"success": true, "message": "shared vault initialized"})
}

// handleSharedVaultUnlock 解锁团队公用保险库（仅管理员）
func (s *Server) handleSharedVaultUnlock(c *gin.Context) {
	if !s.serverMode {
		c.JSON(http.StatusNotFound, gin.H{"error": "shared vault only in server mode"})
		return
	}
	if !middleware.GetIsAdmin(c) {
		c.JSON(http.StatusForbidden, gin.H{"error": "only admin can unlock shared vault"})
		return
	}
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "authentication required"})
		return
	}
	var req struct {
		Passphrase string `json:"passphrase" binding:"required"`
	}
	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}
	if err := s.daemonClient.UnlockSharedVault(userToken, req.Passphrase); err != nil {
		c.JSON(http.StatusUnauthorized, gin.H{"error": err.Error()})
		return
	}
	c.JSON(http.StatusOK, gin.H{"success": true, "message": "shared vault unlocked"})
}

// handleSharedVaultLock 锁定团队公用保险库（仅管理员）
func (s *Server) handleSharedVaultLock(c *gin.Context) {
	if !s.serverMode {
		c.JSON(http.StatusNotFound, gin.H{"error": "shared vault only in server mode"})
		return
	}
	if !middleware.GetIsAdmin(c) {
		c.JSON(http.StatusForbidden, gin.H{"error": "only admin can lock shared vault"})
		return
	}
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "authentication required"})
		return
	}
	if err := s.daemonClient.LockSharedVault(userToken); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	c.JSON(http.StatusOK, gin.H{"success": true, "message": "shared vault locked"})
}

// handleListProviders 列出 Provider
func (s *Server) handleListProviders(c *gin.Context) {
	s.ensureDaemonToken(c)
	providers, err := s.daemonClient.ListProviders()
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{
			"error":   "failed to list providers",
			"details": err.Error(),
		})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"providers": providers,
		"total":     len(providers),
	})
}

// handleCreateProvider 创建 Provider
func (s *Server) handleCreateProvider(c *gin.Context) {
	var req struct {
		Name        string   `json:"name" binding:"required"`
		Type        string   `json:"type" binding:"required"`
		Credential  string   `json:"credential"`
		Username    string   `json:"username"`
		Password    string   `json:"password"`
		Description string   `json:"description"`
		BaseURL     string   `json:"base_url"`
		Tags        []string `json:"tags"`
		Scope       string   `json:"scope"` // "personal" | "shared"，空为 personal
	}

	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}

	// 根据类型校验必填字段
	isUsernameType := req.Type == "username_password" || req.Type == "basic"
	if isUsernameType {
		if req.Username == "" || req.Password == "" {
			c.JSON(http.StatusBadRequest, gin.H{"error": "username and password are required for this type"})
			return
		}
	} else {
		if req.Credential == "" {
			c.JSON(http.StatusBadRequest, gin.H{"error": "credential is required for this type"})
			return
		}
	}

	// 非 custom 类型 base_url 必填
	if req.Type != "custom" && req.BaseURL == "" {
		c.JSON(http.StatusBadRequest, gin.H{"error": "base_url is required for this provider type"})
		return
	}

	s.ensureDaemonToken(c)
	scope := req.Scope
	if scope != "shared" {
		scope = "personal"
	}
	if err := s.daemonClient.CreateProvider(req.Name, req.Type, req.Credential, req.Username, req.Password, req.Description, req.BaseURL, scope); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	audit.GetStore().Record(&audit.Event{
		Action: "create_provider", Provider: req.Name, Status: "success", IP: c.ClientIP(),
		SessionID: middleware.GetSessionID(c),
	})
	c.JSON(http.StatusCreated, gin.H{
		"message": "provider created",
		"name":    req.Name,
	})
}

// handleGetProvider 获取单个 Provider 详情
func (s *Server) handleGetProvider(c *gin.Context) {
	name := c.Param("name")
	s.ensureDaemonToken(c)
	provider, err := s.daemonClient.GetProvider(name)
	if err != nil {
		c.JSON(http.StatusNotFound, gin.H{
			"error": err.Error(),
		})
		return
	}

	c.JSON(http.StatusOK, provider)
}

// handleUpdateProvider 更新 Provider
func (s *Server) handleUpdateProvider(c *gin.Context) {
	name := c.Param("name")

	var req struct {
		Credential  string `json:"credential"`
		Username    string `json:"username"`
		Password    string `json:"password"`
		Description string `json:"description"`
		BaseURL     string `json:"base_url"`
		Scope       string `json:"scope"`
	}
	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}
	s.ensureDaemonToken(c)
	scope := req.Scope
	if scope != "shared" {
		scope = "personal"
	}
	if err := s.daemonClient.UpdateProvider(name, req.Credential, req.Username, req.Password, req.Description, req.BaseURL, scope); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	audit.GetStore().Record(&audit.Event{
		Action: "update_provider", Provider: name, Status: "success", IP: c.ClientIP(),
		SessionID: middleware.GetSessionID(c),
	})
	c.JSON(http.StatusOK, gin.H{
		"success": true,
		"message": "provider updated",
		"name":    name,
	})
}

// handleDeleteProvider 删除 Provider（query scope=shared 可删团队凭证）
func (s *Server) handleDeleteProvider(c *gin.Context) {
	name := c.Param("name")
	scope := c.Query("scope")
	if scope != "shared" {
		scope = "personal"
	}
	s.ensureDaemonToken(c)
	if err := s.daemonClient.DeleteProvider(name, scope); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	audit.GetStore().Record(&audit.Event{
		Action: "delete_provider", Provider: name, Status: "success", IP: c.ClientIP(),
		SessionID: middleware.GetSessionID(c),
	})
	c.JSON(http.StatusOK, gin.H{
		"message": "provider " + name + " deleted",
	})
}

// handleGetAudit 获取审计日志
func (s *Server) handleGetAudit(c *gin.Context) {
	var opts audit.QueryOptions
	if err := c.ShouldBindQuery(&opts); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid query parameters"})
		return
	}

	// 设置默认值
	if opts.Page <= 0 {
		opts.Page = 1
	}
	if opts.PageSize <= 0 {
		opts.PageSize = 20
	}

	events, total, err := audit.GetStore().Query(opts)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": "failed to query audit log"})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"events": events,
		"total":  total,
	})
}

// ─── Server 模式专属 Handler ──────────────────────────────────────────────────

// handleRegister 注册新用户（仅 server 模式）
func (s *Server) handleRegister(c *gin.Context) {
	var req struct {
		Username string `json:"username" binding:"required"`
		Password string `json:"password" binding:"required,min=6"`
	}
	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request: " + err.Error()})
		return
	}

	if err := s.daemonClient.RegisterUser(req.Username, req.Password); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": err.Error()})
		return
	}

	c.JSON(http.StatusCreated, gin.H{
		"success":  true,
		"message":  "User registered successfully",
		"username": req.Username,
	})
}

// handleCreateAPIToken 创建长期 API Token（server 模式）
func (s *Server) handleCreateAPIToken(c *gin.Context) {
	// 从 JWT 中提取用户 token（存储在 claims 的 session_token 字段）
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "user token required"})
		return
	}

	var req struct {
		Name string `json:"name"`
	}
	_ = c.ShouldBindJSON(&req)
	if req.Name == "" {
		req.Name = "My Token"
	}

	tokenID, rawToken, err := s.daemonClient.CreateAPIToken(userToken, req.Name)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}

	c.JSON(http.StatusCreated, gin.H{
		"success":  true,
		"token_id": tokenID,
		"token":    rawToken,
		"name":     req.Name,
		"message":  "Token created. Save it now — it will not be shown again.",
	})
}

// handleListAPITokens 列出 API Token（server 模式）
func (s *Server) handleListAPITokens(c *gin.Context) {
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "user token required"})
		return
	}

	tokens, err := s.daemonClient.ListAPITokens(userToken)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"tokens": tokens,
		"total":  len(tokens),
	})
}

// handleRevokeAPIToken 撤销 API Token（server 模式）
func (s *Server) handleRevokeAPIToken(c *gin.Context) {
	tokenID := c.Param("id")
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "user token required"})
		return
	}

	if err := s.daemonClient.RevokeAPIToken(userToken, tokenID); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"success": true,
		"message": "Token revoked",
	})
}

// handleGetCurrentUser 获取当前用户信息（server 模式）
func (s *Server) handleGetCurrentUser(c *gin.Context) {
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "user token required"})
		return
	}

	// 列出 token 来验证用户确实存在（同时拿到 username）
	claims, exists := c.Get("claims")
	if !exists {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "not authenticated"})
		return
	}

	c.JSON(http.StatusOK, gin.H{
		"username": middleware.GetUsername(c),
		"is_admin": middleware.GetIsAdmin(c),
		"claims":   claims,
		"mode":     "server",
	})
}

// handleListUsers 列出所有用户（仅管理员）
func (s *Server) handleListUsers(c *gin.Context) {
	if !s.serverMode {
		c.JSON(http.StatusNotFound, gin.H{"error": "not available"})
		return
	}
	if !middleware.GetIsAdmin(c) {
		c.JSON(http.StatusForbidden, gin.H{"error": "only admin can list users"})
		return
	}
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "authentication required"})
		return
	}
	users, err := s.daemonClient.ListUsers(userToken)
	if err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	c.JSON(http.StatusOK, gin.H{"users": users})
}

// handleSetAdmin 设置用户是否为管理员（仅管理员可调）
func (s *Server) handleSetAdmin(c *gin.Context) {
	if !s.serverMode {
		c.JSON(http.StatusNotFound, gin.H{"error": "not available"})
		return
	}
	if !middleware.GetIsAdmin(c) {
		c.JSON(http.StatusForbidden, gin.H{"error": "only admin can set admin role"})
		return
	}
	userToken := s.extractUserToken(c)
	if userToken == "" {
		c.JSON(http.StatusUnauthorized, gin.H{"error": "authentication required"})
		return
	}
	username := c.Param("username")
	if username == "" {
		c.JSON(http.StatusBadRequest, gin.H{"error": "username required"})
		return
	}
	var req struct {
		IsAdmin bool `json:"is_admin"`
	}
	if err := c.ShouldBindJSON(&req); err != nil {
		c.JSON(http.StatusBadRequest, gin.H{"error": "invalid request"})
		return
	}
	if err := s.daemonClient.SetAdmin(userToken, username, req.IsAdmin); err != nil {
		c.JSON(http.StatusInternalServerError, gin.H{"error": err.Error()})
		return
	}
	c.JSON(http.StatusOK, gin.H{"success": true, "message": "admin role updated"})
}

// extractUserToken 从 gin context 中提取用户的 daemon API token
// 在 server 模式下，用户登录后会得到一个 daemon token，存放在 JWT claims 的 "daemon_token" 字段
func (s *Server) extractUserToken(c *gin.Context) string {
	// 优先从 AuthMiddleware 注入的上下文取（走了认证中间件的路由）
	if dt, exists := c.Get("daemon_token"); exists {
		if s, ok := dt.(string); ok && s != "" {
			return s
		}
	}

	// 降级：直接从 Authorization header 解析 JWT（vault/init、vault/unlock 等未经中间件的路由）
	authHeader := c.GetHeader("Authorization")
	if authHeader == "" {
		return ""
	}
	parts := strings.SplitN(authHeader, " ", 2)
	if len(parts) != 2 || parts[0] != "Bearer" {
		return ""
	}
	return middleware.ParseDaemonToken(parts[1])
}
