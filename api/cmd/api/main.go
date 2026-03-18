package main

import (
	"log"
	"os"

	"github.com/blingsec/vault/api/internal/audit"
	"github.com/blingsec/vault/api/internal/server"
)

func main() {
	log.Println("Blingsec Vault API starting...")

	// 初始化审计存储
	dataDir := os.Getenv("BLINGSEC_DATA_DIR")
	if dataDir == "" {
		homeDir, _ := os.UserHomeDir()
		dataDir = homeDir + "/.blingsec"
	}
	if err := audit.InitStore(dataDir); err != nil {
		log.Printf("Warning: failed to init audit store: %v", err)
	}
	defer audit.GetStore().Close()

	s := server.New()
	if err := s.Start(":50002"); err != nil {
		log.Fatalf("Failed to start server: %v", err)
	}
}
