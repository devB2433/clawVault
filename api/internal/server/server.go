package server

import (
	"log"
	"net/http"
	"os"

	"github.com/blingsec/vault/api/internal/daemon"
	"github.com/blingsec/vault/api/internal/middleware"
	"github.com/gin-gonic/gin"
)

// Server API 服务器
type Server struct {
	router       *gin.Engine
	daemonClient *daemon.Client
	serverMode   bool // VAULT_MODE=server
}

// New 创建新的服务器
func New() *Server {
	gin.SetMode(gin.ReleaseMode)
	router := gin.New()
	router.Use(gin.Recovery())

	// 创建 Daemon 客户端（支持 DAEMON_URL 环境变量）
	daemonURL := os.Getenv("DAEMON_URL")
	if daemonURL == "" {
		daemonURL = "http://127.0.0.1:50001"
	}
	daemonClient := daemon.NewClient(daemonURL)

	// 检测运行模式
	serverMode := os.Getenv("VAULT_MODE") == "server"

	s := &Server{
		router:       router,
		daemonClient: daemonClient,
		serverMode:   serverMode,
	}
	s.setupRoutes()

	return s
}

// setupRoutes 设置路由
func (s *Server) setupRoutes() {
	// 健康检查（无需认证）
	s.router.GET("/health", func(c *gin.Context) {
		c.JSON(http.StatusOK, gin.H{"status": "ok"})
	})
	s.router.GET("/ready", func(c *gin.Context) {
		// 检查 Daemon 连接
		if err := s.daemonClient.HealthCheck(); err != nil {
			c.JSON(http.StatusServiceUnavailable, gin.H{"status": "not ready", "error": err.Error()})
			return
		}
		c.JSON(http.StatusOK, gin.H{"status": "ready"})
	})

	// API 路由组
	api := s.router.Group("/api")
	{
		// 认证（无需认证）
		auth := api.Group("/auth")
		{
			auth.POST("/login", s.handleLogin)
			auth.POST("/logout", s.handleLogout)
			auth.GET("/verify", middleware.AuthMiddleware(), s.handleVerify)

			// server 模式专属：用户注册
			if s.serverMode {
				auth.POST("/register", s.handleRegister)
			}
		}

		// 保险库状态、初始化和解锁（无需认证）
		api.GET("/vault/status", s.handleVaultStatus)
		api.POST("/vault/init", s.handleVaultInit)
		api.POST("/vault/unlock", s.handleVaultUnlock)

		// 需要认证的路由
		protected := api.Group("")
		protected.Use(middleware.AuthMiddleware())
		{
			// 保险库操作
			vault := protected.Group("/vault")
			{
				vault.POST("/lock", s.handleVaultLock)
				if s.serverMode {
					vault.GET("/shared-status", s.handleSharedVaultStatus)
					vault.POST("/shared-init", s.handleSharedVaultInit)
					vault.POST("/shared-unlock", s.handleSharedVaultUnlock)
					vault.POST("/shared-lock", s.handleSharedVaultLock)
				}
			}

			// Provider
			providers := protected.Group("/providers")
			{
				providers.GET("", s.handleListProviders)
				providers.POST("", s.handleCreateProvider)
				providers.GET("/:name", s.handleGetProvider)
				providers.PUT("/:name", s.handleUpdateProvider)
				providers.DELETE("/:name", s.handleDeleteProvider)
			}

			// 审计
			protected.GET("/audit", s.handleGetAudit)

			// server 模式专属：API Token 管理
			if s.serverMode {
				tokens := protected.Group("/auth/tokens")
				{
					tokens.POST("", s.handleCreateAPIToken)
					tokens.GET("", s.handleListAPITokens)
					tokens.DELETE("/:id", s.handleRevokeAPIToken)
				}
				// 当前用户信息
				protected.GET("/users/me", s.handleGetCurrentUser)
				// 用户管理（仅管理员）
				protected.GET("/users", s.handleListUsers)
				protected.PUT("/users/:username/admin", s.handleSetAdmin)
			}
		}
	}
}

// Start 启动服务器
func (s *Server) Start(addr string) error {
	log.Printf("Server listening on %s (mode: %s)", addr, s.getModeName())
	return s.router.Run(addr)
}

func (s *Server) getModeName() string {
	if s.serverMode {
		return "server"
	}
	return "local"
}
