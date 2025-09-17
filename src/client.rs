use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use color_eyre::eyre::{Result, eyre};
use tokio::sync::mpsc;
use std::fs;
use crate::config::DataRobotConfig;
use crate::event::AppEvent;

#[derive(Debug, Clone)]
pub struct DataRobotClient {
    client: Client,
    config: DataRobotConfig,
}

#[derive(Debug, Deserialize)]
pub struct PaginatedResponse<T> {
    pub data: Vec<T>,
    pub count: u32,
    pub next: Option<String>,
    pub previous: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Deployment {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub status: String,
    pub model: Option<Value>,
}

impl DataRobotClient {
    pub fn new(config: DataRobotConfig) -> Self {
        let client = Client::new();
        Self { client, config }
    }

    pub async fn get(&self, route: &str) -> Result<Response> {
        let url = format!("{}/{}", self.config.endpoint.trim_end_matches('/'), route.trim_start_matches('/'));
        
        let response = self.client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.config.api_token))
            .header("Content-Type", "application/json")
            .send()
            .await
            .map_err(|e| eyre!("Failed to send GET request to {}: {}", url, e))?;

        if !response.status().is_success() {
            let status = response.status();
            let error_body = response.text().await.unwrap_or_else(|_| "No response body".to_string());
            return Err(eyre!("GET request failed with status {}: {}\nResponse: {}", status, url, error_body));
        }

        Ok(response)
    }

    pub async fn post(&self, route: &str, body: Value) -> Result<Response> {
        let url = format!("{}/{}", self.config.endpoint.trim_end_matches('/'), route.trim_start_matches('/'));
        
        let response = self.client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.config.api_token))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| eyre!("Failed to send POST request to {}: {}", url, e))?;

        if !response.status().is_success() {
            return Err(eyre!("POST request failed with status {}: {}", response.status(), url));
        }

        Ok(response)
    }

    pub async fn patch(&self, route: &str, body: Value) -> Result<Response> {
        let url = format!("{}/{}", self.config.endpoint.trim_end_matches('/'), route.trim_start_matches('/'));
        
        let response = self.client
            .patch(&url)
            .header("Authorization", format!("Bearer {}", self.config.api_token))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| eyre!("Failed to send PATCH request to {}: {}", url, e))?;

        if !response.status().is_success() {
            return Err(eyre!("PATCH request failed with status {}: {}", response.status(), url));
        }

        Ok(response)
    }

    pub async fn delete(&self, route: &str) -> Result<Response> {
        let url = format!("{}/{}", self.config.endpoint.trim_end_matches('/'), route.trim_start_matches('/'));
        
        let response = self.client
            .delete(&url)
            .header("Authorization", format!("Bearer {}", self.config.api_token))
            .header("Content-Type", "application/json")
            .send()
            .await
            .map_err(|e| eyre!("Failed to send DELETE request to {}: {}", url, e))?;

        if !response.status().is_success() {
            return Err(eyre!("DELETE request failed with status {}: {}", response.status(), url));
        }

        Ok(response)
    }

    pub async fn get_deployments(&self, offset: Option<u32>, limit: Option<u32>) -> Result<PaginatedResponse<Deployment>> {
        // DataRobot URLs MUST end with a forward slash
        let mut route = "deployments/".to_string();
        
        let mut params = Vec::new();
        if let Some(offset) = offset {
            params.push(format!("offset={}", offset));
        }
        if let Some(limit) = limit {
            params.push(format!("limit={}", limit));
        }
        
        if !params.is_empty() {
            route.push('?');
            route.push_str(&params.join("&"));
        }

        let response = self.get(&route).await?;
        
        // First, let's see what the raw response looks like
        let response_text = response.text().await
            .map_err(|e| eyre!("Failed to read response text: {}", e))?;
        
        let deployments: PaginatedResponse<Deployment> = serde_json::from_str(&response_text)
            .map_err(|e| eyre!("Failed to parse deployments response: {}. Response was: {}", e, &response_text[..response_text.len().min(200)]))?;

        Ok(deployments)
    }

    pub async fn get_all_deployments(&self) -> Result<Vec<Deployment>> {
        let mut all_deployments = Vec::new();
        let mut offset = 0;
        let limit = 100; // Reasonable batch size

        loop {
            let response = self.get_deployments(Some(offset), Some(limit)).await?;
            let deployments_count = response.data.len();
            
            all_deployments.extend(response.data);
            
            // If we got fewer than the limit, we've reached the end
            if deployments_count < limit as usize {
                break;
            }
            
            offset += limit;
        }

        // Check for local agent and add it if available
        if Self::check_local_agent_available().await {
            let local_agent = Self::create_local_agent_deployment();
            all_deployments.insert(0, local_agent); // Insert at the beginning
        }

        Ok(all_deployments)
    }

    pub async fn get_all_deployments_with_progress(
        &self, 
        progress_sender: mpsc::UnboundedSender<AppEvent>
    ) -> Result<Vec<Deployment>> {
        let mut all_deployments = Vec::new();
        let mut offset = 0;
        let limit = 100; // Reasonable batch size
        let mut page_number = 0;
        let mut total_pages = None;

        loop {
            let response = self.get_deployments(Some(offset), Some(limit)).await?;
            let deployments_count = response.data.len();
            
            all_deployments.extend(response.data);
            page_number += 1;

            // Calculate total pages from the first response
            if total_pages.is_none() && response.count > 0 {
                total_pages = Some((response.count as f64 / limit as f64).ceil() as usize);
            }
            
            // Send progress update with page information
            let _ = progress_sender.send(AppEvent::DeploymentFetchProgress {
                pages_fetched: page_number,
                total_pages,
            });
            
            // If we got fewer than the limit, we've reached the end
            if deployments_count < limit as usize {
                break;
            }
            
            offset += limit;
            
            // Small delay to make progress visible
            tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        }

        // Check for local agent and add it if available
        if Self::check_local_agent_available().await {
            let local_agent = Self::create_local_agent_deployment();
            all_deployments.insert(0, local_agent); // Insert at the beginning
        }

        Ok(all_deployments)
    }

    /// Test connectivity to DataRobot API
    pub async fn test_connectivity(&self) -> Result<()> {
        // Try the basic API endpoint first - DataRobot URLs MUST end with forward slash
        let test_routes = vec![
            "deployments/?limit=1",
        ];

        let mut last_error = None;
        
        for route in test_routes {
            eprintln!("Trying route: {}", route);
            match self.get(route).await {
                Ok(_response) => {
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("✗ Failed route {}: {}", route, e);
                    last_error = Some(e);
                }
            }
        }
        
        Err(last_error.unwrap_or_else(|| eyre!("All connectivity tests failed")))
    }

    /// Get the cross-platform data directory path
    fn get_data_dir() -> Result<std::path::PathBuf> {
        let home_dir = dirs::home_dir()
            .ok_or_else(|| eyre!("Could not determine home directory"))?;
        
        let data_dir = home_dir.join(".datarobot").join("dr-llm-cli").join("data");
        Ok(data_dir)
    }

    /// Save deployments to JSON file
    pub fn save_deployments_to_file(deployments: &[Deployment]) -> Result<()> {
        // Get the cross-platform data directory
        let data_dir = Self::get_data_dir()?;
        
        // Create data directory if it doesn't exist
        if !data_dir.exists() {
            fs::create_dir_all(&data_dir)
                .map_err(|e| eyre!("Failed to create data directory: {}", e))?;
        }

        let json = serde_json::to_string_pretty(deployments)
            .map_err(|e| eyre!("Failed to serialize deployments: {}", e))?;

        let deployments_file = data_dir.join("all_deployments.json");
        fs::write(deployments_file, json)
            .map_err(|e| eyre!("Failed to write deployments file: {}", e))?;

        Ok(())
    }

    /// Load deployments from JSON file if it exists
    pub fn load_deployments_from_file() -> Result<Option<Vec<Deployment>>> {
        // Get the cross-platform data directory
        let data_dir = Self::get_data_dir()?;
        let deployments_file = data_dir.join("all_deployments.json");
        
        if !deployments_file.exists() {
            return Ok(None);
        }

        let json = fs::read_to_string(&deployments_file)
            .map_err(|e| eyre!("Failed to read deployments file: {}", e))?;

        let deployments: Vec<Deployment> = serde_json::from_str(&json)
            .map_err(|e| eyre!("Failed to parse deployments from file: {}", e))?;

        eprintln!("Loaded {} deployments from {}", deployments.len(), deployments_file.display());
        Ok(Some(deployments))
    }

    /// Filter deployments by target types (TextGeneration or AgenticWorkflow)
    pub fn filter_llm_deployments(deployments: &[Deployment]) -> Vec<Deployment> {
        deployments
            .iter()
            .filter(|deployment| {
                if let Some(ref model) = deployment.model {
                    if let Some(target_type) = model.get("targetType") {
                        if let Some(target_type_str) = target_type.as_str() {
                            return target_type_str == "TextGeneration" || target_type_str == "AgenticWorkflow";
                        }
                    }
                }
                false
            })
            .cloned()
            .collect()
    }

    /// Create mock deployments for testing
    pub fn create_mock_deployments() -> Vec<Deployment> {
        use serde_json::json;
        
        vec![
            Deployment {
                id: "mock-1".to_string(),
                label: "Mock LLM Deployment 1".to_string(),
                description: Some("A mock deployment for testing".to_string()),
                status: "active".to_string(),
                model: Some(json!({
                    "targetType": "TextGeneration",
                    "modelType": "LLM",
                    "deployedAt": "2024-03-15T10:30:00Z"
                })),
            },
            Deployment {
                id: "mock-2".to_string(),
                label: "Mock Agentic Deployment".to_string(),
                description: Some("Another mock deployment".to_string()),
                status: "active".to_string(),
                model: Some(json!({
                    "targetType": "AgenticWorkflow",
                    "modelType": "Agent",
                    "deployedAt": "2024-03-16T14:22:00Z"
                })),
            },
            Deployment {
                id: "mock-3".to_string(),
                label: "Mock Binary Classification".to_string(),
                description: Some("Mock non-LLM deployment".to_string()),
                status: "inactive".to_string(),
                model: Some(json!({
                    "targetType": "BinaryClassification",
                    "modelType": "Classifier",
                    "deployedAt": "2024-03-14T09:15:00Z"
                })),
            },
        ]
    }

    /// Send a chat message to a deployment using OpenAI-compatible API
    pub async fn send_chat_message(&self, deployment_id: &str, messages: &[crate::app::ChatMessage], model_name: &str) -> Result<String> {
        // Handle local agent differently
        if deployment_id == "local-agent" {
            return self.send_chat_message_to_local_agent(messages, model_name).await;
        }

        // Convert chat messages to OpenAI format
        let openai_messages: Vec<serde_json::Value> = messages
            .iter()
            .map(|msg| {
                serde_json::json!({
                    "role": msg.role,
                    "content": msg.content
                })
            })
            .collect();

        // Create OpenAI-compatible request body with full conversation history
        let request_body = serde_json::json!({
            "model": model_name,
            "messages": openai_messages,
            "max_tokens": 1000,
            "temperature": 0.7
        });

        // Use the deployment's chat completions endpoint
        let route = format!("deployments/{}/chat/completions", deployment_id);
        
        let response = self.post(&route, request_body).await?;
        let response_text = response.text().await
            .map_err(|e| eyre!("Failed to read response text: {}", e))?;

        // Parse the response to extract the generated text
        let response_json: serde_json::Value = serde_json::from_str(&response_text)
            .map_err(|e| eyre!("Failed to parse response JSON: {}. Response was: {}", e, &response_text[..response_text.len().min(200)]))?;

        // Extract the content from OpenAI-compatible chat completions response
        // Expected structure: {"choices": [{"message": {"content": "..."}}]}
        if let Some(choices) = response_json.get("choices") {
            if let Some(choices_array) = choices.as_array() {
                if let Some(first_choice) = choices_array.first() {
                    if let Some(message) = first_choice.get("message") {
                        if let Some(content) = message.get("content") {
                            if let Some(content_str) = content.as_str() {
                                return Ok(content_str.to_string());
                            }
                        }
                    }
                }
            }
        }

        // Fallback: try DataRobot's prediction format
        if let Some(data) = response_json.get("data") {
            if let Some(data_array) = data.as_array() {
                if let Some(first_item) = data_array.first() {
                    if let Some(prediction) = first_item.get("prediction") {
                        if let Some(prediction_str) = prediction.as_str() {
                            return Ok(prediction_str.to_string());
                        }
                    }
                }
            }
        }

        // Final fallback: return the raw response if we can't parse it
        Ok(response_text)
    }

    /// Send a chat message to the local agent
    async fn send_chat_message_to_local_agent(&self, messages: &[crate::app::ChatMessage], model_name: &str) -> Result<String> {
        // Convert chat messages to the format expected by the local agent
        let openai_messages: Vec<serde_json::Value> = messages
            .iter()
            .map(|msg| {
                serde_json::json!({
                    "role": msg.role,
                    "content": msg.content
                })
            })
            .collect();

        // Create request body for local agent
        let request_body = serde_json::json!({
            "model": model_name,
            "messages": openai_messages,
            "max_tokens": 1000,
            "temperature": 0.7
        });

        // Send request to local agent
        let response = self.client
            .post("http://localhost:8842/chat/completions")
            .json(&request_body)
            .send()
            .await
            .map_err(|e| eyre!("Failed to send request to local agent: {}", e))?;

        if !response.status().is_success() {
            return Err(eyre!("Local agent request failed with status: {}", response.status()));
        }

        let response_text = response.text().await
            .map_err(|e| eyre!("Failed to read response from local agent: {}", e))?;

        // Parse the response to extract the generated text
        let response_json: serde_json::Value = serde_json::from_str(&response_text)
            .map_err(|e| eyre!("Failed to parse local agent response JSON: {}. Response was: {}", e, &response_text[..response_text.len().min(200)]))?;

        // Extract the content from OpenAI-compatible chat completions response
        if let Some(choices) = response_json.get("choices") {
            if let Some(choices_array) = choices.as_array() {
                if let Some(first_choice) = choices_array.first() {
                    if let Some(message) = first_choice.get("message") {
                        if let Some(content) = message.get("content") {
                            if let Some(content_str) = content.as_str() {
                                return Ok(content_str.to_string());
                            }
                        }
                    }
                }
            }
        }

        // Fallback: return the raw response if we can't parse it
        Ok(response_text)
    }

    /// Send a streaming chat message to a deployment using OpenAI-compatible API
    pub async fn send_chat_message_streaming(&self, deployment_id: &str, messages: &[crate::app::ChatMessage], event_sender: tokio::sync::mpsc::UnboundedSender<crate::event::Event>, model_name: &str) -> Result<()> {
        // Handle local agent differently
        if deployment_id == "local-agent" {
            return self.send_chat_message_streaming_to_local_agent(messages, event_sender, model_name).await;
        }

        // Convert chat messages to OpenAI format
        let openai_messages: Vec<serde_json::Value> = messages
            .iter()
            .map(|msg| {
                serde_json::json!({
                    "role": msg.role,
                    "content": msg.content
                })
            })
            .collect();

        // Create OpenAI-compatible request body with streaming enabled
        let request_body = serde_json::json!({
            "model": model_name,
            "messages": openai_messages,
            "max_tokens": 1000,
            "temperature": 0.7,
            "stream": true
        });

        // Use the deployment's chat completions endpoint
        let route = format!("deployments/{}/chat/completions", deployment_id);
        
        let response = self.post(&route, request_body).await?;
        
        // Check if the response is actually streaming (text/event-stream)
        let content_type = response.headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("");

        if content_type.contains("text/event-stream") {
            // Handle Server-Sent Events streaming
            self.handle_sse_streaming(response, event_sender).await
        } else {
            // Fallback to regular response parsing
            let response_text = response.text().await
                .map_err(|e| eyre!("Failed to read response text: {}", e))?;
            
            // Try to parse as JSON and extract content
            if let Ok(response_json) = serde_json::from_str::<serde_json::Value>(&response_text) {
                if let Some(choices) = response_json.get("choices") {
                    if let Some(choices_array) = choices.as_array() {
                        if let Some(first_choice) = choices_array.first() {
                            if let Some(message) = first_choice.get("message") {
                                if let Some(content) = message.get("content") {
                                    if let Some(content_str) = content.as_str() {
                                        // Send as a single chunk
                                        self.send_stream_chunk(content_str.to_string(), &event_sender).await?;
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            
            // Final fallback: send the raw response as a single chunk
            self.send_stream_chunk(response_text, &event_sender).await?;
            Ok(())
        }
    }

    /// Send a streaming chat message to the local agent
    async fn send_chat_message_streaming_to_local_agent(&self, messages: &[crate::app::ChatMessage], event_sender: tokio::sync::mpsc::UnboundedSender<crate::event::Event>, model_name: &str) -> Result<()> {
        // Convert chat messages to the format expected by the local agent
        let openai_messages: Vec<serde_json::Value> = messages
            .iter()
            .map(|msg| {
                serde_json::json!({
                    "role": msg.role,
                    "content": msg.content
                })
            })
            .collect();

        // Create request body for local agent with streaming enabled
        let request_body = serde_json::json!({
            "model": model_name,
            "messages": openai_messages,
            "max_tokens": 1000,
            "temperature": 0.7,
            "stream": true
        });

        // Send request to local agent
        let response = self.client
            .post("http://localhost:8842/chat/completions")
            .json(&request_body)
            .send()
            .await
            .map_err(|e| eyre!("Failed to send streaming request to local agent: {}", e))?;

        if !response.status().is_success() {
            return Err(eyre!("Local agent streaming request failed with status: {}", response.status()));
        }

        // Check if the response is actually streaming (text/event-stream)
        let content_type = response.headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("");

        if content_type.contains("text/event-stream") {
            // Handle Server-Sent Events streaming
            self.handle_sse_streaming(response, event_sender).await
        } else {
            // Fallback to regular response parsing
            let response_text = response.text().await
                .map_err(|e| eyre!("Failed to read response from local agent: {}", e))?;
            
            // Try to parse as JSON and extract content
            if let Ok(response_json) = serde_json::from_str::<serde_json::Value>(&response_text) {
                if let Some(choices) = response_json.get("choices") {
                    if let Some(choices_array) = choices.as_array() {
                        if let Some(first_choice) = choices_array.first() {
                            if let Some(message) = first_choice.get("message") {
                                if let Some(content) = message.get("content") {
                                    if let Some(content_str) = content.as_str() {
                                        // Send as a single chunk
                                        self.send_stream_chunk(content_str.to_string(), &event_sender).await?;
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            
            // Final fallback: send the raw response as a single chunk
            self.send_stream_chunk(response_text, &event_sender).await?;
            Ok(())
        }
    }

    /// Handle Server-Sent Events streaming response
    async fn handle_sse_streaming(&self, response: Response, event_sender: tokio::sync::mpsc::UnboundedSender<crate::event::Event>) -> Result<()> {
        let response_text = response.text().await
            .map_err(|e| eyre!("Failed to read streaming response: {}", e))?;
        
        // Split by lines and process each line
        for line in response_text.lines() {
            if line.starts_with("data: ") {
                let data = &line[6..]; // Remove "data: " prefix
                
                if data == "[DONE]" {
                    break;
                }
                
                // Parse the JSON data
                if let Ok(chunk_json) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(choices) = chunk_json.get("choices") {
                        if let Some(choices_array) = choices.as_array() {
                            if let Some(first_choice) = choices_array.first() {
                                if let Some(delta) = first_choice.get("delta") {
                                    if let Some(content) = delta.get("content") {
                                        if let Some(content_str) = content.as_str() {
                                            self.send_stream_chunk(content_str.to_string(), &event_sender).await?;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        
        Ok(())
    }

    /// Send a streaming chunk via event system
    async fn send_stream_chunk(&self, content: String, event_sender: &tokio::sync::mpsc::UnboundedSender<crate::event::Event>) -> Result<()> {
        let _ = event_sender.send(crate::event::Event::App(
            crate::event::AppEvent::ChatStreamChunk { content }
        ));
        Ok(())
    }

    /// Check if local agent server is running on localhost:8842
    pub async fn check_local_agent_available() -> bool {
        let client = Client::new();
        match client.get("http://localhost:8842/health/").send().await {
            Ok(response) => response.status().is_success(),
            Err(_) => false,
        }
    }

    /// Create a local agent deployment entry
    pub fn create_local_agent_deployment() -> Deployment {
        use serde_json::json;
        
        Deployment {
            id: "local-agent".to_string(),
            label: "Local Agent".to_string(),
            description: Some("Local agent running on localhost:8842".to_string()),
            status: "active".to_string(),
            model: Some(json!({
                "targetType": "AgenticWorkflow",
                "modelType": "LocalAgent",
                "deployedAt": chrono::Utc::now().to_rfc3339()
            })),
        }
    }

    /// Get deployment logs using POST -> status polling -> GET workflow
    pub async fn get_deployment_logs(&self, deployment_id: &str) -> Result<Vec<String>> {
        // Step 1: POST to initiate logs request
        let logs_route = format!("customModelDeployments/{}/logs/", deployment_id);
        let post_body = serde_json::json!({}); // Empty body for POST request
        
        let post_response = self.post(&logs_route, post_body).await?;
        let post_text = post_response.text().await
            .map_err(|e| eyre!("Failed to read POST response text: {}", e))?;

        // Parse status ID from response
        let status_json: serde_json::Value = serde_json::from_str(&post_text)
            .map_err(|e| eyre!("Failed to parse status response JSON: {}. Response was: {}", e, &post_text[..post_text.len().min(200)]))?;

        let status_id = status_json.get("statusId")
            .and_then(|id| id.as_str())
            .ok_or_else(|| eyre!("No statusId found in response: {}", post_text))?;

        // Step 2: Poll status until COMPLETED, capturing logs when first available
        let status_route = format!("status/{}/", status_id);
        let mut attempts = 0;
        let max_attempts = 60; // 5 minutes with 5-second intervals
        let mut captured_logs: Option<String> = None;
        
        loop {
            if attempts >= max_attempts {
                return Err(eyre!("Status polling timed out after {} attempts", max_attempts));
            }

            let status_response = self.get(&status_route).await?;
            let status_text = status_response.text().await
                .map_err(|e| eyre!("Failed to read status response text: {}", e))?;

            // Check if this response contains logs and we haven't captured them yet
            if captured_logs.is_none() && (status_text.contains("custom-model logs") || status_text.contains("Starting Custom Model")) {
                captured_logs = Some(status_text.clone());
            }

            // Try to parse as JSON first, but handle non-JSON responses gracefully
            let status = if let Ok(status_json) = serde_json::from_str::<serde_json::Value>(&status_text) {
                status_json.get("status")
                    .and_then(|s| s.as_str())
                    .unwrap_or("UNKNOWN")
                    .to_string()
            } else {
                // If it's not JSON, check if it looks like logs (contains "custom-model logs" or similar)
                if status_text.contains("custom-model logs") || status_text.contains("Starting Custom Model") {
                    "COMPLETED".to_string() // Treat logs response as completion
                } else {
                    "UNKNOWN".to_string()
                }
            };

            match status.as_str() {
                "COMPLETED" => break,
                "FAILED" | "ERROR" => {
                    return Err(eyre!("Status polling failed with status: {}", status));
                }
                _ => {
                    // Still processing, wait and retry
                    tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                    attempts += 1;
                }
            }
        }

        // Step 3: Return captured logs if available, otherwise try Location header
        if let Some(captured_logs) = captured_logs {
            // We captured logs during polling, return them
            let logs = captured_logs.lines().map(|s| s.to_string()).collect();
            return Ok(logs);
        }

        // Step 4: Try to get logs from Location header if no logs were captured
        let final_status_response = self.get(&status_route).await?;
        
        // Extract headers before consuming the response
        let location_header = final_status_response.headers()
            .get("Location")
            .and_then(|h| h.to_str().ok())
            .map(|s| s.to_string());
            
        let final_status_text = final_status_response.text().await
            .map_err(|e| eyre!("Failed to read final status response text: {}", e))?;

        // Check if this response contains logs
        if final_status_text.contains("custom-model logs") || final_status_text.contains("Starting Custom Model") {
            // The status response contains logs
            let logs = final_status_text.lines().map(|s| s.to_string()).collect();
            return Ok(logs);
        }

        // Step 5: Try to get logs from Location header if available
        if let Some(location_header) = location_header {
            
            let logs_response = self.client
                .get(location_header)
                .header("Authorization", format!("Bearer {}", self.config.api_token))
                .header("Content-Type", "application/json")
                .send()
                .await
                .map_err(|e| eyre!("Failed to fetch logs from Location URL: {}", e))?;

            if !logs_response.status().is_success() {
                return Err(eyre!("Failed to fetch logs: status {}", logs_response.status()));
            }

            let logs_text = logs_response.text().await
                .map_err(|e| eyre!("Failed to read logs response text: {}", e))?;

            let logs = logs_text.lines().map(|s| s.to_string()).collect();
            Ok(logs)
        } else {
            // No logs found anywhere
            Err(eyre!("No logs found in status response or Location header"))
        }
    }

    /// Change deployment status (active/inactive)
    pub async fn change_deployment_status(&self, deployment_id: &str, status: &str) -> Result<()> {
        let route = format!("deployments/{}/status/", deployment_id);
        let body = serde_json::json!({
            "status": status
        });
        
        self.patch(&route, body).await?;
        Ok(())
    }

    /// Delete a deployment
    pub async fn delete_deployment(&self, deployment_id: &str) -> Result<()> {
        let route = format!("deployments/{}/", deployment_id);
        self.delete(&route).await?;
        Ok(())
    }
}