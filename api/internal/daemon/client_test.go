package daemon

import (
	"encoding/json"
	"testing"
)

func TestSetAPIToken(t *testing.T) {
	c := NewClient("http://127.0.0.1:50001")
	if c.apiToken != "" {
		t.Fatal("initial apiToken should be empty")
	}
	c.SetAPIToken("user-token-123")
	if c.apiToken != "user-token-123" {
		t.Fatalf("apiToken not set: %q", c.apiToken)
	}
}

func TestExtractText(t *testing.T) {
	// Success case
	resp := &MCPResponse{
		JSONRPC: "2.0",
		ID:      "1",
		Result:  json.RawMessage(`{"content":[{"type":"text","text":"hello world"}]}`),
	}
	text, err := extractText(resp)
	if err != nil {
		t.Fatal(err)
	}
	if text != "hello world" {
		t.Errorf("expected hello world, got %q", text)
	}

	// Empty content
	resp2 := &MCPResponse{Result: json.RawMessage(`{"content":[]}`)}
	_, err = extractText(resp2)
	if err == nil {
		t.Fatal("expected error for empty content")
	}
}
