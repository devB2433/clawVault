package daemon

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"time"
)

// Client Daemon 客户端
type Client struct {
	baseURL    string
	httpClient *http.Client
	// server 模式：每次请求携带的 API Token（代表当前操作用户）
	apiToken string
}

// NewClient 创建新的 Daemon 客户端
func NewClient(baseURL string) *Client {
	return &Client{
		baseURL: baseURL,
		httpClient: &http.Client{
			Timeout: 30 * time.Second,
		},
	}
}

// VaultStatus 保险库状态
type VaultStatus struct {
	Initialized bool `json:"initialized"`
	Unlocked    bool `json:"unlocked"`
}

// Provider Provider 信息
type Provider struct {
	Name        string   `json:"name"`
	Type        string   `json:"type"`
	Description string   `json:"description,omitempty"`
	BaseURL     string   `json:"base_url,omitempty"`
	Tags        []string `json:"tags,omitempty"`
	CreatedAt   string   `json:"created_at,omitempty"`
	UpdatedAt   string   `json:"updated_at,omitempty"`
	Scope       string   `json:"scope,omitempty"` // "personal" | "shared" (server 模式)
}

// MCPRequest MCP 请求
type MCPRequest struct {
	JSONRPC string      `json:"jsonrpc"`
	ID      string      `json:"id"`
	Method  string      `json:"method"`
	Params  interface{} `json:"params,omitempty"`
}

// MCPResponse MCP 响应
type MCPResponse struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      string          `json:"id"`
	Result  json.RawMessage `json:"result,omitempty"`
	Error   *MCPError       `json:"error,omitempty"`
}

// MCPError MCP 错误
type MCPError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

// callMCP 调用 MCP 接口
func (c *Client) callMCP(method string, params interface{}) (*MCPResponse, error) {
	return c.callMCPWithToken(method, params, "")
}

// callMCPWithToken 调用 MCP 接口，可传入用户 token（server 模式）
func (c *Client) callMCPWithToken(method string, params interface{}, token string) (*MCPResponse, error) {
	// 如果 params 是 tools/call 且有 arguments map，注入 _token
	if token == "" {
		token = c.apiToken
	}
	if token != "" && method == "tools/call" {
		if m, ok := params.(map[string]interface{}); ok {
			args, hasArgs := m["arguments"].(map[string]interface{})
			if !hasArgs {
				args = map[string]interface{}{}
			}
			args["_token"] = token
			m["arguments"] = args
		}
	}

	req := MCPRequest{
		JSONRPC: "2.0",
		ID:      "1",
		Method:  method,
		Params:  params,
	}

	body, err := json.Marshal(req)
	if err != nil {
		return nil, fmt.Errorf("marshal request: %w", err)
	}

	resp, err := c.httpClient.Post(c.baseURL+"/mcp", "application/json", bytes.NewReader(body))
	if err != nil {
		return nil, fmt.Errorf("http request: %w", err)
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return nil, fmt.Errorf("read response: %w", err)
	}

	var mcpResp MCPResponse
	if err := json.Unmarshal(respBody, &mcpResp); err != nil {
		return nil, fmt.Errorf("unmarshal response: %w", err)
	}

	if mcpResp.Error != nil {
		return nil, fmt.Errorf("mcp error: %s", mcpResp.Error.Message)
	}

	return &mcpResp, nil
}

// GetVaultStatus 获取保险库状态
func (c *Client) GetVaultStatus() (*VaultStatus, error) {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "vault_status",
	})
	if err != nil {
		return nil, err
	}

	// 解析 result.content[0].text
	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return nil, fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return nil, fmt.Errorf("no content in response")
	}

	var status VaultStatus
	if err := json.Unmarshal([]byte(content.Content[0].Text), &status); err != nil {
		return nil, fmt.Errorf("parse status: %w", err)
	}

	return &status, nil
}

// GetVaultStatusWithToken 获取指定用户的保险库状态（server 模式）
func (c *Client) GetVaultStatusWithToken(userToken string) (*VaultStatus, error) {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name":      "vault_status",
		"arguments": map[string]interface{}{},
	}, userToken)
	if err != nil {
		return nil, err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return nil, fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return nil, fmt.Errorf("no content in response")
	}

	var status VaultStatus
	if err := json.Unmarshal([]byte(content.Content[0].Text), &status); err != nil {
		return nil, fmt.Errorf("parse status: %w", err)
	}

	return &status, nil
}

// ListProviders 列出所有 Provider
func (c *Client) ListProviders() ([]Provider, error) {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "list_providers",
	})
	if err != nil {
		return nil, err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return nil, fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return nil, fmt.Errorf("no content in response")
	}

	var result struct {
		Providers []Provider `json:"providers"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return nil, fmt.Errorf("parse providers: %w", err)
	}

	return result.Providers, nil
}

// GetCredential 获取凭证
func (c *Client) GetCredential(provider string) (string, error) {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "get_credential",
		"arguments": map[string]interface{}{
			"provider": provider,
		},
	})
	if err != nil {
		return "", err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return "", fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return "", fmt.Errorf("no content in response")
	}

	return content.Content[0].Text, nil
}

// HealthCheck 健康检查
func (c *Client) HealthCheck() error {
	resp, err := c.httpClient.Get(c.baseURL + "/health")
	if err != nil {
		return err
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("health check failed: %d", resp.StatusCode)
	}

	return nil
}

// InitVault 初始化保险库
func (c *Client) InitVault(passphrase string) error {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "vault_init",
		"arguments": map[string]interface{}{
			"passphrase": passphrase,
		},
	})
	if err != nil {
		return err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return fmt.Errorf("no content in response")
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}

	if !result.Success {
		return fmt.Errorf("init failed: %s", result.Error)
	}

	return nil
}

// UnlockVault 解锁保险库
func (c *Client) UnlockVault(passphrase string) error {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "vault_unlock",
		"arguments": map[string]interface{}{
			"passphrase": passphrase,
		},
	})
	if err != nil {
		return err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return fmt.Errorf("no content in response")
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}

	if !result.Success {
		return fmt.Errorf("unlock failed: %s", result.Error)
	}

	return nil
}

// CreateProvider 创建 Provider（scope 为空或 "personal" 为个人；"shared" 为团队公用，仅 server 模式）
func (c *Client) CreateProvider(name, providerType, credential, username, password, description, baseURL, scope string) error {
	args := map[string]interface{}{
		"name": name,
		"type": providerType,
	}
	if description != "" {
		args["description"] = description
	}
	if baseURL != "" {
		args["base_url"] = baseURL
	}
	if scope != "" {
		args["scope"] = scope
	}
	if providerType == "username_password" || providerType == "basic" {
		args["username"] = username
		args["password"] = password
	} else {
		args["credential"] = credential
	}

	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name":      "create_provider",
		"arguments": args,
	})
	if err != nil {
		return err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return fmt.Errorf("no content in response")
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}

	if !result.Success {
		return fmt.Errorf("create provider failed: %s", result.Error)
	}

	return nil
}

// LockVault 锁定保险库
func (c *Client) LockVault() error {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "vault_lock",
	})
	if err != nil {
		return err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return fmt.Errorf("parse content: %w", err)
	}
	if len(content.Content) == 0 {
		return fmt.Errorf("no content in response")
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return fmt.Errorf("lock failed: %s", result.Error)
	}
	return nil
}

// GetProvider 获取单个 Provider 详情（不含凭证）
func (c *Client) GetProvider(name string) (*Provider, error) {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "get_provider_info",
		"arguments": map[string]interface{}{
			"provider": name,
		},
	})
	if err != nil {
		return nil, err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return nil, fmt.Errorf("parse content: %w", err)
	}
	if len(content.Content) == 0 {
		return nil, fmt.Errorf("no content in response")
	}

	var result struct {
		Status      string   `json:"status"`
		Error       string   `json:"error,omitempty"`
		Name        string   `json:"name"`
		Type        string   `json:"type"`
		Description string   `json:"description"`
		BaseURL     string   `json:"base_url"`
		Tags        []string `json:"tags"`
		CreatedAt   string   `json:"created_at"`
		UpdatedAt   string   `json:"updated_at"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return nil, fmt.Errorf("parse result: %w", err)
	}
	if result.Status != "ok" {
		return nil, fmt.Errorf("%s", result.Error)
	}
	return &Provider{
		Name:        result.Name,
		Type:        result.Type,
		Description: result.Description,
		BaseURL:     result.BaseURL,
		Tags:        result.Tags,
		CreatedAt:   result.CreatedAt,
		UpdatedAt:   result.UpdatedAt,
	}, nil
}

// UpdateProvider 更新 Provider 凭证或描述（scope 可选："personal" | "shared"）
func (c *Client) UpdateProvider(name, credential, username, password, description, baseURL, scope string) error {
	args := map[string]interface{}{
		"name": name,
	}
	if description != "" {
		args["description"] = description
	}
	if baseURL != "" {
		args["base_url"] = baseURL
	}
	if scope != "" {
		args["scope"] = scope
	}
	if username != "" {
		args["username"] = username
		args["password"] = password
	} else if credential != "" {
		args["credential"] = credential
	}

	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name":      "update_provider",
		"arguments": args,
	})
	if err != nil {
		return err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return fmt.Errorf("parse content: %w", err)
	}
	if len(content.Content) == 0 {
		return fmt.Errorf("no content in response")
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return fmt.Errorf("update provider failed: %s", result.Error)
	}
	return nil
}

// DeleteProvider 删除 Provider（scope 可选："personal" | "shared"）
func (c *Client) DeleteProvider(name, scope string) error {
	args := map[string]interface{}{"name": name}
	if scope != "" {
		args["scope"] = scope
	}
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name":      "delete_provider",
		"arguments": args,
	})
	if err != nil {
		return err
	}

	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return fmt.Errorf("parse content: %w", err)
	}

	if len(content.Content) == 0 {
		return fmt.Errorf("no content in response")
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(content.Content[0].Text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}

	if !result.Success {
		return fmt.Errorf("delete provider failed: %s", result.Error)
	}

	return nil
}

// ─── Server 模式专属方法 ──────────────────────────────────────────────────────

// SetAPIToken 设置当前客户端绑定的用户 token（server 模式登录后调用）
func (c *Client) SetAPIToken(token string) {
	c.apiToken = token
}

// SystemLoginResult 系统登录结果
type SystemLoginResult struct {
	Success  bool   `json:"success"`
	Username string `json:"username"`
	Token    string `json:"token"`
	TokenID  string `json:"token_id"`
	IsAdmin  bool   `json:"is_admin"`
	Error    string `json:"error,omitempty"`
}

// SystemLogin 系统账号登录（server 模式），返回 token
func (c *Client) SystemLogin(username, password string) (*SystemLoginResult, error) {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "system_login",
		"arguments": map[string]interface{}{
			"username": username,
			"password": password,
		},
	})
	if err != nil {
		return nil, err
	}

	text, err := extractText(resp)
	if err != nil {
		return nil, err
	}

	var result SystemLoginResult
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return nil, fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return nil, fmt.Errorf("login failed: %s", result.Error)
	}
	return &result, nil
}

// RegisterUser 注册新用户（server 模式）
func (c *Client) RegisterUser(username, password string) error {
	resp, err := c.callMCP("tools/call", map[string]interface{}{
		"name": "register_user",
		"arguments": map[string]interface{}{
			"username": username,
			"password": password,
		},
	})
	if err != nil {
		return err
	}

	text, err := extractText(resp)
	if err != nil {
		return err
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return fmt.Errorf("register failed: %s", result.Error)
	}
	return nil
}

// APITokenInfo API Token 信息（不含明文）
type APITokenInfo struct {
	ID         string  `json:"id"`
	Name       string  `json:"name"`
	CreatedAt  string  `json:"created_at"`
	LastUsedAt *string `json:"last_used_at"`
}

// CreateAPIToken 创建长期 API Token（server 模式，需要用户 token）
func (c *Client) CreateAPIToken(userToken, name string) (string, string, error) {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "create_token",
		"arguments": map[string]interface{}{
			"name": name,
		},
	}, userToken)
	if err != nil {
		return "", "", err
	}

	text, err := extractText(resp)
	if err != nil {
		return "", "", err
	}

	var result struct {
		Success bool   `json:"success"`
		TokenID string `json:"token_id"`
		Token   string `json:"token"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return "", "", fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return "", "", fmt.Errorf("create token failed: %s", result.Error)
	}
	return result.TokenID, result.Token, nil
}

// ListAPITokens 列出用户的 API Token（server 模式，需要用户 token）
func (c *Client) ListAPITokens(userToken string) ([]APITokenInfo, error) {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name":      "list_tokens",
		"arguments": map[string]interface{}{},
	}, userToken)
	if err != nil {
		return nil, err
	}

	text, err := extractText(resp)
	if err != nil {
		return nil, err
	}

	var result struct {
		Success bool           `json:"success"`
		Tokens  []APITokenInfo `json:"tokens"`
		Error   string         `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return nil, fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return nil, fmt.Errorf("list tokens failed: %s", result.Error)
	}
	return result.Tokens, nil
}

// RevokeAPIToken 撤销 API Token（server 模式，需要用户 token）
func (c *Client) RevokeAPIToken(userToken, tokenID string) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "revoke_token",
		"arguments": map[string]interface{}{
			"token_id": tokenID,
		},
	}, userToken)
	if err != nil {
		return err
	}

	text, err := extractText(resp)
	if err != nil {
		return err
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return fmt.Errorf("revoke token failed: %s", result.Error)
	}
	return nil
}

// UnlockVaultWithToken 解锁指定用户的 vault（server 模式，需要用户 token）
func (c *Client) UnlockVaultWithToken(userToken, passphrase string) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "vault_unlock",
		"arguments": map[string]interface{}{
			"passphrase": passphrase,
		},
	}, userToken)
	if err != nil {
		return err
	}

	text, err := extractText(resp)
	if err != nil {
		return err
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return fmt.Errorf("unlock failed: %s", result.Error)
	}
	return nil
}

// InitVaultWithToken 初始化指定用户的 vault（server 模式，需要用户 token）
func (c *Client) InitVaultWithToken(userToken, passphrase string) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "vault_init",
		"arguments": map[string]interface{}{
			"passphrase": passphrase,
		},
	}, userToken)
	if err != nil {
		return err
	}

	text, err := extractText(resp)
	if err != nil {
		return err
	}

	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return fmt.Errorf("parse result: %w", err)
	}
	if !result.Success {
		return fmt.Errorf("init failed: %s", result.Error)
	}
	return nil
}

// SharedVaultStatus 团队公用保险库状态（仅 server 模式）
func (c *Client) SharedVaultStatus(userToken string) (map[string]interface{}, error) {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name":      "shared_vault_status",
		"arguments": map[string]interface{}{},
	}, userToken)
	if err != nil {
		return nil, err
	}
	text, err := extractText(resp)
	if err != nil {
		return nil, err
	}
	var out map[string]interface{}
	if err := json.Unmarshal([]byte(text), &out); err != nil {
		return nil, err
	}
	return out, nil
}

// InitSharedVault 初始化团队公用保险库
func (c *Client) InitSharedVault(userToken, passphrase string) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "shared_vault_init",
		"arguments": map[string]interface{}{"passphrase": passphrase},
	}, userToken)
	if err != nil {
		return err
	}
	text, err := extractText(resp)
	if err != nil {
		return err
	}
	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return err
	}
	if !result.Success {
		return fmt.Errorf("%s", result.Error)
	}
	return nil
}

// UnlockSharedVault 解锁团队公用保险库
func (c *Client) UnlockSharedVault(userToken, passphrase string) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "shared_vault_unlock",
		"arguments": map[string]interface{}{"passphrase": passphrase},
	}, userToken)
	if err != nil {
		return err
	}
	text, err := extractText(resp)
	if err != nil {
		return err
	}
	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return err
	}
	if !result.Success {
		return fmt.Errorf("%s", result.Error)
	}
	return nil
}

// LockSharedVault 锁定团队公用保险库
func (c *Client) LockSharedVault(userToken string) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name":      "shared_vault_lock",
		"arguments": map[string]interface{}{},
	}, userToken)
	if err != nil {
		return err
	}
	text, err := extractText(resp)
	if err != nil {
		return err
	}
	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return err
	}
	if !result.Success {
		return fmt.Errorf("%s", result.Error)
	}
	return nil
}

// UserInfo 用户信息（不含密码）
type UserInfo struct {
	Username string `json:"username"`
	IsAdmin  bool   `json:"is_admin"`
}

// ListUsers 列出所有用户（仅管理员）
func (c *Client) ListUsers(userToken string) ([]UserInfo, error) {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name":      "list_users",
		"arguments": map[string]interface{}{},
	}, userToken)
	if err != nil {
		return nil, err
	}
	text, err := extractText(resp)
	if err != nil {
		return nil, err
	}
	var result struct {
		Success bool       `json:"success"`
		Error   string     `json:"error,omitempty"`
		Users   []UserInfo `json:"users"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return nil, err
	}
	if !result.Success {
		return nil, fmt.Errorf("%s", result.Error)
	}
	return result.Users, nil
}

// SetAdmin 设置用户是否为管理员（仅管理员可调）
func (c *Client) SetAdmin(userToken, username string, isAdmin bool) error {
	resp, err := c.callMCPWithToken("tools/call", map[string]interface{}{
		"name": "set_admin",
		"arguments": map[string]interface{}{
			"username": username,
			"is_admin": isAdmin,
		},
	}, userToken)
	if err != nil {
		return err
	}
	text, err := extractText(resp)
	if err != nil {
		return err
	}
	var result struct {
		Success bool   `json:"success"`
		Error   string `json:"error,omitempty"`
	}
	if err := json.Unmarshal([]byte(text), &result); err != nil {
		return err
	}
	if !result.Success {
		return fmt.Errorf("%s", result.Error)
	}
	return nil
}

// extractText 从 MCP 响应中提取 content[0].text
func extractText(resp *MCPResponse) (string, error) {
	var content struct {
		Content []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(resp.Result, &content); err != nil {
		return "", fmt.Errorf("parse content: %w", err)
	}
	if len(content.Content) == 0 {
		return "", fmt.Errorf("no content in response")
	}
	return content.Content[0].Text, nil
}
