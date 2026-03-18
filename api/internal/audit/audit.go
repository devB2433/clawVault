package audit

import (
	"database/sql"
	"fmt"
	"os"
	"path/filepath"
	"sync"
	"time"

	_ "modernc.org/sqlite"
)

// Event 审计事件
type Event struct {
	ID        string    `json:"id"`
	Timestamp time.Time `json:"timestamp"`
	Action    string    `json:"action"`
	Provider  string    `json:"provider,omitempty"`
	Status    string    `json:"status"`
	IP        string    `json:"ip,omitempty"`
	SessionID string    `json:"session_id,omitempty"`
	Details   string    `json:"details,omitempty"`
}

// Store 审计存储
type Store struct {
	db   *sql.DB
	path string
	mu   sync.RWMutex
}

var (
	globalStore *Store
	once        sync.Once
)

// InitStore 初始化审计存储
func InitStore(dataDir string) error {
	var initErr error
	once.Do(func() {
		// 确保目录存在
		if err := os.MkdirAll(dataDir, 0755); err != nil {
			initErr = fmt.Errorf("failed to create data directory: %w", err)
			return
		}

		dbPath := filepath.Join(dataDir, "audit.db")
		db, err := sql.Open("sqlite", dbPath)
		if err != nil {
			initErr = fmt.Errorf("failed to open database: %w", err)
			return
		}

		// 创建表
		schema := `
		CREATE TABLE IF NOT EXISTS audit_events (
			id TEXT PRIMARY KEY,
			timestamp DATETIME NOT NULL,
			action TEXT NOT NULL,
			provider TEXT,
			status TEXT NOT NULL,
			ip TEXT,
			session_id TEXT,
			details TEXT
		);
		CREATE INDEX IF NOT EXISTS idx_timestamp ON audit_events(timestamp);
		CREATE INDEX IF NOT EXISTS idx_action ON audit_events(action);
		`
		if _, err := db.Exec(schema); err != nil {
			initErr = fmt.Errorf("failed to create schema: %w", err)
			return
		}

		globalStore = &Store{
			db:   db,
			path: dbPath,
		}
	})

	return initErr
}

// GetStore 获取全局存储实例
func GetStore() *Store {
	return globalStore
}

// Record 记录审计事件
func (s *Store) Record(event *Event) error {
	if s == nil || s.db == nil {
		return nil // 审计存储未初始化，静默忽略
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	if event.ID == "" {
		event.ID = generateID()
	}
	if event.Timestamp.IsZero() {
		event.Timestamp = time.Now()
	}

	_, err := s.db.Exec(`
		INSERT INTO audit_events (id, timestamp, action, provider, status, ip, session_id, details)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?)
	`, event.ID, event.Timestamp, event.Action, event.Provider, event.Status, event.IP, event.SessionID, event.Details)

	return err
}

// Query 查询审计事件
func (s *Store) Query(opts QueryOptions) ([]Event, int, error) {
	if s == nil || s.db == nil {
		return []Event{}, 0, nil
	}

	s.mu.RLock()
	defer s.mu.RUnlock()

	// 构建查询条件
	where := "WHERE 1=1"
	args := []interface{}{}

	if opts.Action != "" {
		where += " AND action = ?"
		args = append(args, opts.Action)
	}
	if opts.StartDate != "" {
		where += " AND timestamp >= ?"
		args = append(args, opts.StartDate+" 00:00:00")
	}
	if opts.EndDate != "" {
		where += " AND timestamp <= ?"
		args = append(args, opts.EndDate+" 23:59:59")
	}

	// 获取总数
	var total int
	countQuery := "SELECT COUNT(*) FROM audit_events " + where
	if err := s.db.QueryRow(countQuery, args...).Scan(&total); err != nil {
		return nil, 0, err
	}

	// 分页
	offset := (opts.Page - 1) * opts.PageSize
	query := `SELECT id, timestamp, action, provider, status, ip, session_id, details 
			  FROM audit_events ` + where + ` ORDER BY timestamp DESC LIMIT ? OFFSET ?`
	args = append(args, opts.PageSize, offset)

	rows, err := s.db.Query(query, args...)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()

	var events []Event
	for rows.Next() {
		var e Event
		var provider, ip, sessionID, details sql.NullString
		if err := rows.Scan(&e.ID, &e.Timestamp, &e.Action, &provider, &e.Status, &ip, &sessionID, &details); err != nil {
			return nil, 0, err
		}
		e.Provider = provider.String
		e.IP = ip.String
		e.SessionID = sessionID.String
		e.Details = details.String
		events = append(events, e)
	}

	return events, total, nil
}

// QueryOptions 查询选项
type QueryOptions struct {
	Page      int    `form:"page"`
	PageSize  int    `form:"page_size"`
	Action    string `form:"action"`
	StartDate string `form:"start_date"`
	EndDate   string `form:"end_date"`
}

// Close 关闭存储
func (s *Store) Close() error {
	if s != nil && s.db != nil {
		return s.db.Close()
	}
	return nil
}

func generateID() string {
	return fmt.Sprintf("%d", time.Now().UnixNano())
}
