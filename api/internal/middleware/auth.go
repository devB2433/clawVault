package middleware

import (
	"crypto/rand"
	"log"
	"net/http"
	"os"
	"strings"
	"time"

	"github.com/gin-gonic/gin"
	"github.com/golang-jwt/jwt/v5"
)

// jwtSecret 从环境变量 BLINGSEC_JWT_SECRET 读取；若未设置则随机生成（重启后会话失效）
var jwtSecret = func() []byte {
	if s := os.Getenv("BLINGSEC_JWT_SECRET"); s != "" {
		return []byte(s)
	}
	log.Println("[WARN] BLINGSEC_JWT_SECRET not set, using random key (sessions won't survive restart)")
	key := make([]byte, 32)
	if _, err := rand.Read(key); err != nil {
		// 极端情况下 fallback 到硬编码（不应发生）
		return []byte("blingsec-vault-fallback-key-random")
	}
	return key
}()

// Claims JWT 声明
type Claims struct {
	SessionID   string `json:"session_id"`
	Username    string `json:"username,omitempty"`     // server 模式：用户名
	DaemonToken string `json:"daemon_token,omitempty"` // server 模式：daemon API token
	IsAdmin     bool   `json:"is_admin,omitempty"`     // server 模式：是否管理员
	jwt.RegisteredClaims
}

// AuthMiddleware 认证中间件
func AuthMiddleware() gin.HandlerFunc {
	return func(c *gin.Context) {
		authHeader := c.GetHeader("Authorization")
		if authHeader == "" {
			c.JSON(http.StatusUnauthorized, gin.H{
				"error": "missing authorization header",
			})
			c.Abort()
			return
		}

		parts := strings.SplitN(authHeader, " ", 2)
		if len(parts) != 2 || parts[0] != "Bearer" {
			c.JSON(http.StatusUnauthorized, gin.H{
				"error": "invalid authorization format",
			})
			c.Abort()
			return
		}

		tokenString := parts[1]
		claims := &Claims{}

		token, err := jwt.ParseWithClaims(tokenString, claims, func(token *jwt.Token) (interface{}, error) {
			return jwtSecret, nil
		})

		if err != nil || !token.Valid {
			c.JSON(http.StatusUnauthorized, gin.H{
				"error": "invalid token",
			})
			c.Abort()
			return
		}

		// 将 claims 存入上下文
		c.Set("session_id", claims.SessionID)
		c.Set("username", claims.Username)
		c.Set("daemon_token", claims.DaemonToken)
		c.Set("is_admin", claims.IsAdmin)
		c.Set("claims", map[string]interface{}{
			"session_id":   claims.SessionID,
			"username":     claims.Username,
			"daemon_token": claims.DaemonToken,
			"is_admin":     claims.IsAdmin,
		})
		c.Next()
	}
}

// GenerateToken 生成 JWT Token（local 模式）
func GenerateToken(sessionID string) (string, error) {
	return GenerateTokenFull(sessionID, "", "", false)
}

// GetIsAdmin 从上下文获取是否管理员（server 模式）
func GetIsAdmin(c *gin.Context) bool {
	if v, exists := c.Get("is_admin"); exists {
		if b, ok := v.(bool); ok {
			return b
		}
	}
	return false
}

// GenerateTokenFull 生成 JWT Token（支持 server 模式附加字段）
func GenerateTokenFull(sessionID, username, daemonToken string, isAdmin bool) (string, error) {
	claims := &Claims{
		SessionID:   sessionID,
		Username:    username,
		DaemonToken: daemonToken,
		IsAdmin:     isAdmin,
		RegisteredClaims: jwt.RegisteredClaims{
			ExpiresAt: jwt.NewNumericDate(time.Now().Add(24 * time.Hour)),
			IssuedAt:  jwt.NewNumericDate(time.Now()),
			Issuer:    "blingsec-vault",
		},
	}

	token := jwt.NewWithClaims(jwt.SigningMethodHS256, claims)
	return token.SignedString(jwtSecret)
}

// GetSessionID 从上下文获取 Session ID
func GetSessionID(c *gin.Context) string {
	if sessionID, exists := c.Get("session_id"); exists {
		return sessionID.(string)
	}
	return ""
}

// GetUsername 从上下文获取用户名（server 模式）
func GetUsername(c *gin.Context) string {
	if username, exists := c.Get("username"); exists {
		if s, ok := username.(string); ok {
			return s
		}
	}
	return ""
}

// ParseDaemonToken 从 JWT token 字符串中提取 daemon_token 字段（无需 gin context）
func ParseDaemonToken(tokenString string) string {
	claims := &Claims{}
	token, err := jwt.ParseWithClaims(tokenString, claims, func(token *jwt.Token) (interface{}, error) {
		return jwtSecret, nil
	})
	if err != nil || !token.Valid {
		return ""
	}
	return claims.DaemonToken
}

// GetDaemonToken 从上下文获取 daemon API token（server 模式）
func GetDaemonToken(c *gin.Context) string {
	if dt, exists := c.Get("daemon_token"); exists {
		if s, ok := dt.(string); ok {
			return s
		}
	}
	return ""
}
