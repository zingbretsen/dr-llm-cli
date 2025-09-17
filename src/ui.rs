use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Style, Stylize},
    widgets::{Block, BorderType, Gauge, List, ListItem, Paragraph, Widget, Wrap},
};

use crate::app::App;

impl Widget for &App {
    /// Renders the user interface widgets.
    ///
    // This is where you add new widgets.
    // See the following resources:
    // - https://docs.rs/ratatui/latest/ratatui/widgets/index.html
    // - https://github.com/ratatui/ratatui/tree/master/examples
    fn render(self, area: Rect, buf: &mut Buffer) {
        match self.chat_mode {
            crate::app::ChatMode::Chat => self.render_chat_mode(area, buf),
            crate::app::ChatMode::Browsing => self.render_browsing_mode(area, buf),
        }
    }
}

impl App {
    fn render_chat_mode(&self, area: Rect, buf: &mut Buffer) {
        if self.chat_state.show_help {
            self.render_help_overlay(area, buf);
            return;
        }

        if self.chat_state.model_input_mode {
            self.render_model_input_dialog(area, buf);
            return;
        }

        // Split layout if logs are shown
        let (main_area, logs_area) = if self.chat_state.show_logs && area.width >= 100 {
            let horizontal_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(60), // Chat area
                    Constraint::Percentage(40), // Logs area
                ])
                .split(area);
            (horizontal_chunks[0], Some(horizontal_chunks[1]))
        } else {
            (area, None)
        };

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Min(3), // Chat messages
                Constraint::Length(3), // Input area
                Constraint::Length(3), // Footer
            ])
            .split(main_area);

        // Header
        let deployment_name = self.chat_state.active_deployment
            .as_ref()
            .map(|d| d.label.as_str())
            .unwrap_or("Unknown Deployment");
        
        let mode_indicator = match self.chat_state.input_mode {
            crate::app::ChatInputMode::Insert => "INSERT",
            crate::app::ChatInputMode::Normal => "NORMAL",
        };
        
        let pane_indicator = match self.chat_state.active_pane {
            crate::app::ChatPane::Input => "INPUT",
            crate::app::ChatPane::Messages => "MESSAGES",
            crate::app::ChatPane::Logs => "LOGS",
        };
        
        let header_text = format!("Chat with: {} | Model: {} | Mode: {} | Pane: {} | Tab to switch | Press Esc to exit", 
            deployment_name, self.chat_state.model_name, mode_indicator, pane_indicator);
        let header = Paragraph::new(header_text)
            .block(Block::bordered().border_type(BorderType::Rounded))
            .fg(Color::Cyan)
            .bg(Color::Black)
            .centered();
        header.render(chunks[0], buf);

        // Chat messages with scrolling
        let messages_text = if self.chat_state.messages.is_empty() {
            "No messages yet. Type a message and press Enter to send.".to_string()
        } else {
            self.format_messages_content(chunks[1].height)
        };

        let waiting_indicator = if self.chat_state.waiting_for_response {
            if self.chat_state.is_streaming {
                "\n\n[Streaming response...]"
            } else {
                "\n\n[Waiting for response...]"
            }
        } else {
            ""
        };

        // Add streaming response if currently streaming
        let streaming_text = if self.chat_state.is_streaming && !self.chat_state.streaming_response.is_empty() {
            format!("\n\nAI: {}\n", self.chat_state.streaming_response)
        } else {
            String::new()
        };

        let full_messages_text = format!("{}{}{}", messages_text, streaming_text, waiting_indicator);

        let border_style = if self.chat_state.active_pane == crate::app::ChatPane::Messages {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::White)
        };

        let messages_paragraph = Paragraph::new(full_messages_text)
            .block(Block::bordered().title("Chat Messages").border_type(BorderType::Rounded).border_style(border_style))
            .wrap(Wrap { trim: true })
            .fg(Color::White);
        messages_paragraph.render(chunks[1], buf);

        // Input area
        let mode_prefix = match self.chat_state.input_mode {
            crate::app::ChatInputMode::Insert => "> ",
            crate::app::ChatInputMode::Normal => "N> ",
        };
        let input_text = format!("{}{}", mode_prefix, self.chat_state.current_input);
        
        let input_border_style = if self.chat_state.active_pane == crate::app::ChatPane::Input {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::White)
        };
        
        let input_paragraph = Paragraph::new(input_text)
            .block(Block::bordered().title("Input").border_type(BorderType::Rounded).border_style(input_border_style))
            .fg(Color::Yellow);
        input_paragraph.render(chunks[2], buf);

        // Footer
        let footer_text = match self.chat_state.active_pane {
            crate::app::ChatPane::Input => {
                match self.chat_state.input_mode {
                    crate::app::ChatInputMode::Insert => "Enter to send, Esc for Normal mode, Backspace to edit, Tab to switch panes, ? for help",
                    crate::app::ChatInputMode::Normal => "i/a to insert, q to quit, h/x to backspace, Tab to switch panes, ? for help",
                }
            }
            crate::app::ChatPane::Messages => "j/k to scroll, gg/G for top/bottom, i to input, Tab to switch panes, q to quit, ? for help",
            crate::app::ChatPane::Logs => {
                if self.chat_state.logs_search_mode {
                    "Type search query, Enter to confirm, Esc to cancel, Tab to switch panes"
                } else {
                    "j/k to scroll, gg/G for top/bottom, / to search, n/N for next/prev match, i to input, Tab to switch panes, q to quit, ? for help"
                }
            }
        };
        let footer = Paragraph::new(footer_text)
            .block(Block::bordered().border_type(BorderType::Rounded))
            .fg(Color::Yellow)
            .bg(Color::Black)
            .centered();
        footer.render(chunks[3], buf);

        // Render logs panel if shown
        if let Some(logs_area) = logs_area {
            self.render_logs_panel(logs_area, buf);
        }
    }

    fn render_help_overlay(&self, area: Rect, buf: &mut Buffer) {
        // Create a centered help window
        let help_width = 80.min(area.width - 4);
        let help_height = 20.min(area.height - 4);
        let help_x = (area.width - help_width) / 2;
        let help_y = (area.height - help_height) / 2;
        
        let help_area = Rect::new(help_x, help_y, help_width, help_height);
        
        // Help content
        let help_text = vec![
            "CHAT MODE HOTKEYS",
            "",
            "INSERT MODE:",
            "  Enter     - Send message",
            "  Esc       - Enter Normal mode",
            "  Backspace - Delete character",
            "  ?         - Show/hide this help",
            "  Any char  - Add to input",
            "",
            "NORMAL MODE:",
            "  i, a      - Enter Insert mode",
            "  q         - Exit chat",
            "  h, x      - Delete character",
            "  l         - Toggle logs panel",
            "  m         - Set model name",
            "  $, 0      - Move cursor (enter Insert)",
            "  A, I      - Move cursor (enter Insert)",
            "  ?         - Show/hide this help",
            "",
            "LOGS PANEL (when focused):",
            "  j, k      - Scroll up/down",
            "  gg, G     - Go to top/bottom",
            "  /         - Start search",
            "  n, N      - Next/previous match",
            "  Esc       - Exit search or unfocus",
            "  l         - Unfocus logs",
            "",
            "Press ? again to close this help",
        ];

        let help_paragraph = Paragraph::new(help_text.join("\n"))
            .block(
                Block::bordered()
                    .title("Help")
                    .title_alignment(Alignment::Center)
                    .border_type(BorderType::Rounded)
            )
            .fg(Color::White)
            .bg(Color::Black)
            .centered();

        help_paragraph.render(help_area, buf);
    }

    fn render_logs_panel(&self, area: Rect, buf: &mut Buffer) {
        let logs_text = if self.chat_state.logs_loading {
            "Loading logs...".to_string()
        } else if let Some(ref error) = self.chat_state.logs_error {
            format!("Error loading logs: {}", error)
        } else if self.chat_state.logs.is_empty() {
            "No logs available".to_string()
        } else {
            // Apply scrolling and search highlighting
            self.format_logs_content(area.height)
        };

        let title = if self.chat_state.logs_search_mode {
            format!("Deployment Logs (Search: /{})", self.chat_state.logs_search_query)
        } else {
            "Deployment Logs".to_string()
        };

        let border_color = if self.chat_state.logs_focused {
            Color::Yellow
        } else {
            Color::White
        };

        let logs_paragraph = Paragraph::new(logs_text)
            .block(
                Block::bordered()
                    .title(title)
                    .title_alignment(Alignment::Left)
                    .border_type(BorderType::Rounded)
                    .border_style(ratatui::style::Style::default().fg(border_color))
            )
            .wrap(Wrap { trim: true })
            .fg(Color::White)
            .bg(Color::Black);

        logs_paragraph.render(area, buf);
    }

    fn format_logs_content(&self, height: u16) -> String {
        if self.chat_state.logs.is_empty() {
            return "No logs available".to_string();
        }

        let viewport_height = height.saturating_sub(2) as usize; // Subtract borders
        let start_idx = self.chat_state.logs_scroll_offset.min(self.chat_state.logs.len().saturating_sub(1));
        let end_idx = (start_idx + viewport_height).min(self.chat_state.logs.len());

        let visible_logs: Vec<String> = self.chat_state.logs[start_idx..end_idx]
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let line_num = start_idx + i + 1;
                let mut formatted_line = format!("{:4}: {}", line_num, line);
                
                // Highlight search matches
                if !self.chat_state.logs_search_query.is_empty() {
                    let query = self.chat_state.logs_search_query.to_lowercase();
                    if line.to_lowercase().contains(&query) {
                        // Add highlighting indicator (using ANSI codes or special characters)
                        formatted_line = format!("> {}", formatted_line);
                    }
                }
                
                formatted_line
            })
            .collect();

        visible_logs.join("\n")
    }

    fn render_browsing_mode(&self, area: Rect, buf: &mut Buffer) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5), // Header/Status
                Constraint::Min(3), // Main content (deployment list + details)
                Constraint::Length(3), // Progress bar
                Constraint::Length(3), // Footer
            ])
            .split(area);

        // Split the main content area horizontally if wide enough
        let active_deployments = self.get_active_deployments();
        let (list_area, details_area) = if area.width >= 120 && !active_deployments.is_empty() {
            let main_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(60), // Deployment list
                    Constraint::Percentage(40), // Details pane
                ])
                .split(chunks[1]);
            (main_chunks[0], Some(main_chunks[1]))
        } else {
            (chunks[1], None)
        };

        // Header area
        let header_block = Block::bordered()
            .title("DataRobot LLM CLI")
            .title_alignment(Alignment::Center)
            .border_type(BorderType::Rounded);

        let deployment_status = if let Some(ref error) = self.deployments_error {
            // Truncate very long error messages for display
            let truncated_error = if error.len() > 100 {
                format!("{}...", &error[..97])
            } else {
                error.clone()
            };
            format!("Error: {}", truncated_error)
        } else if self.deployments_loading {
            if self.pages_fetched == 0 {
                "Fetching deployments... (0 pages fetched)".to_string()
            } else if let Some(total) = self.total_pages {
                format!("Fetching deployments... ({}/{} pages)", self.pages_fetched, total)
            } else {
                format!("Fetching deployments... ({} pages fetched)", self.pages_fetched)
            }
        } else {
            let marked_count = self.marked_deployments.len();
            if marked_count > 0 {
                format!(
                    "Loaded {} deployments ({} LLM/Agentic) - {} marked",
                    self.deployments.len(),
                    self.llm_deployments.len(),
                    marked_count
                )
            } else {
                format!(
                    "Loaded {} deployments ({} LLM/Agentic)",
                    self.deployments.len(),
                    self.llm_deployments.len()
                )
            }
        };

        let instructions = if self.deployments_loading {
            "Loading..."
        } else if self.deployments.is_empty() {
            "No deployments found"
        } else if self.search_mode {
            "Type to filter, Enter to keep filter, Esc to show all"
        } else if self.using_filtered_results {
            if !self.marked_deployments.is_empty() {
                "Filtered results - / to search, A/T/H/S to toggle filters/sort, o to open, Enter to chat (LLM/Agentic), m to mark, D/X to bulk deactivate/delete marked, c to clear status, r to refresh, q to quit"
            } else {
                "Filtered results - / to search, A/T/H/S to toggle filters/sort, o to open, Enter to chat (LLM/Agentic), m to mark, D/X to deactivate/delete, c to clear status, r to refresh, q to quit"
            }
        } else {
            if !self.marked_deployments.is_empty() {
                "j/k/↑/↓/gg/G/^u/^d to navigate, / to search, A/T/H/S to toggle filters/sort, o to open, Enter to chat (LLM/Agentic), m to mark, D/X to bulk deactivate/delete marked, c to clear status, r to refresh, q to quit"
            } else {
                "j/k/↑/↓/gg/G/^u/^d to navigate, / to search, A/T/H/S to toggle filters/sort, o to open, Enter to chat (LLM/Agentic), m to mark, D/X to deactivate/delete, c to clear status, r to refresh, q to quit"
            }
        };

        let status_message_text = if let Some(ref message) = self.status_message {
            let prefix = match self.status_message_type {
                crate::app::StatusMessageType::Success => "✓ ",
                crate::app::StatusMessageType::Error => "✗ ",
                crate::app::StatusMessageType::Info => "ℹ ",
            };
            format!("\n{}{}", prefix, message)
        } else {
            String::new()
        };

        let header_text = format!("{}{}\n{}", deployment_status, status_message_text, instructions);

        let header_paragraph = Paragraph::new(header_text)
            .block(header_block)
            .fg(Color::Cyan)
            .bg(Color::Black)
            .centered();

        header_paragraph.render(chunks[0], buf);

        // Deployment list
        if !active_deployments.is_empty() && !self.deployments_loading {
            // Calculate viewport height (subtract 2 for borders)
            let viewport_height = list_area.height.saturating_sub(2) as usize;
            
            
            // Apply scroll offset to get visible items
            let visible_deployments: Vec<_> = active_deployments
                .iter()
                .skip(self.scroll_offset)
                .take(viewport_height)
                .enumerate()
                .collect();
            
            let list_items: Vec<ListItem> = visible_deployments
                .iter()
                .map(|(visible_index, deployment)| {
                    let actual_index = self.scroll_offset + visible_index;
                    let target_type = deployment.model
                        .as_ref()
                        .and_then(|m| m.get("targetType"))
                        .and_then(|t| t.as_str())
                        .unwrap_or("Unknown");
                    
                    let is_marked = self.marked_deployments.contains(&deployment.id);
                    let mark_indicator = if is_marked { "✓ " } else { "  " };
                    let content = format!("{}{} ({})", mark_indicator, deployment.label, target_type);
                    
                    if actual_index == self.selected_deployment_index {
                        ListItem::new(content).style(Style::default().bg(Color::Blue).fg(Color::White))
                    } else if is_marked {
                        ListItem::new(content).style(Style::default().fg(Color::Green))
                    } else {
                        ListItem::new(content)
                    }
                })
                .collect();

            let status_info = format!(" [{}|{}|{}|sort:{}]", 
                self.status_filter.as_str(), 
                self.target_type_filter.as_str(),
                self.sharing_filter.as_str(),
                self.sort_mode.as_str());
            let list_title = if self.search_mode {
                if self.search_query.is_empty() {
                    format!("All Deployments{} (Search: /)", status_info)
                } else {
                    format!("All Deployments{} (Search: /{}) - {} matches", 
                        status_info, self.search_query, active_deployments.len())
                }
            } else if self.using_filtered_results {
                format!("All Deployments{} (Filtered) - {} matches", status_info, active_deployments.len())
            } else {
                format!("All Deployments{} - {} deployments", status_info, active_deployments.len())
            };

            let list = List::new(list_items)
                .block(
                    Block::bordered()
                        .title(list_title)
                        .title_alignment(Alignment::Left)
                        .border_type(BorderType::Rounded)
                )
                .highlight_style(Style::default().bg(Color::Blue).fg(Color::White));

            list.render(list_area, buf);

            // Render details pane if there's space and a selected deployment
            if let Some(details_area) = details_area {
                self.render_details_pane(details_area, buf);
            }
        } else {
            // Show empty state
            let empty_block = Block::bordered()
                .title("All Deployments")
                .title_alignment(Alignment::Left)
                .border_type(BorderType::Rounded);

            let empty_text = if self.deployments_loading {
                "Loading deployments..."
            } else {
                "No deployments available"
            };

            let empty_paragraph = Paragraph::new(empty_text)
                .block(empty_block)
                .fg(Color::Gray)
                .centered();

            empty_paragraph.render(list_area, buf);
        }

        // Progress bar for deployment fetching
        let progress_ratio = if let Some(total_pages) = self.total_pages {
            if total_pages > 0 {
                let ratio = self.pages_fetched as f64 / total_pages as f64;
                // Clamp ratio between 0.0 and 1.0 to prevent panic
                ratio.max(0.0).min(1.0)
            } else {
                0.0
            }
        } else if self.deployments_loading {
            // Indeterminate progress - use a simple animation
            if self.pages_fetched == 0 { 0.0 } else { 0.5 }
        } else {
            1.0
        };

        let progress_label = if self.deployments_loading {
            if let Some(total_pages) = self.total_pages {
                format!("Pages: {}/{}", self.pages_fetched, total_pages)
            } else if self.pages_fetched == 0 {
                "0 pages fetched".to_string()
            } else {
                format!("{} pages fetched", self.pages_fetched)
            }
        } else if self.deployments_error.is_some() {
            "Failed to load deployments".to_string()
        } else {
            format!("Loaded: {} total, {} LLM/Agentic", self.deployments.len(), self.llm_deployments.len())
        };

        let progress_color = if self.deployments_error.is_some() {
            Color::Red
        } else if self.deployments_loading {
            Color::Yellow
        } else {
            Color::Green
        };

        let progress_bar = Gauge::default()
            .block(Block::bordered().border_type(BorderType::Rounded))
            .gauge_style(progress_color)
            .label(progress_label)
            .ratio(progress_ratio);

        progress_bar.render(chunks[2], buf);

        // Footer with DataRobot info
        let masked_token = self.config.masked_token().unwrap_or_else(|_| "Invalid token".to_string());
        let footer_text = format!(
            "Endpoint: {} | Token: {}",
            self.config.endpoint,
            masked_token
        );

        let footer = Paragraph::new(footer_text)
            .block(Block::bordered().border_type(BorderType::Rounded))
            .fg(Color::Yellow)
            .bg(Color::Black);

        footer.render(chunks[3], buf);
    }
}

impl App {
    fn render_details_pane(&self, area: Rect, buf: &mut Buffer) {
        if let Some(deployment) = self.get_selected_deployment() {
            let details_text = self.format_deployment_details(&deployment);
            
            let details_paragraph = Paragraph::new(details_text)
                .block(
                    Block::bordered()
                        .title("Deployment Details")
                        .title_alignment(Alignment::Left)
                        .border_type(BorderType::Rounded)
                )
                .wrap(Wrap { trim: true })
                .fg(Color::White);

            details_paragraph.render(area, buf);
        } else {
            let empty_block = Block::bordered()
                .title("Deployment Details")
                .title_alignment(Alignment::Left)
                .border_type(BorderType::Rounded);

            let empty_paragraph = Paragraph::new("No deployment selected")
                .block(empty_block)
                .fg(Color::Gray)
                .centered();

            empty_paragraph.render(area, buf);
        }
    }

    fn format_deployment_details(&self, deployment: &crate::client::Deployment) -> String {
        let mut details = String::new();
        
        details.push_str(&format!("Name: {}\n\n", deployment.label));
        details.push_str(&format!("ID: {}\n\n", deployment.id));
        details.push_str(&format!("Status: {}\n\n", deployment.status));
        
        // Add deployment URL
        let deployment_url = self.get_deployment_url(&deployment.id);
        details.push_str(&format!("URL: {}\n\n", deployment_url));
        
        if let Some(ref description) = deployment.description {
            details.push_str(&format!("Description:\n{}\n\n", description));
        } else {
            details.push_str("Description: None\n\n");
        }

        if let Some(ref model) = deployment.model {
            details.push_str("Model Information:\n");
            
            if let Some(target_type) = model.get("targetType") {
                if let Some(target_type_str) = target_type.as_str() {
                    details.push_str(&format!("  Target Type: {}\n", target_type_str));
                }
            }
            
            if let Some(model_type) = model.get("modelType") {
                if let Some(model_type_str) = model_type.as_str() {
                    details.push_str(&format!("  Model Type: {}\n", model_type_str));
                }
            }

            // Add other model fields if they exist
            for (key, value) in model.as_object().unwrap_or(&serde_json::Map::new()) {
                if key != "targetType" && key != "modelType" {
                    details.push_str(&format!("  {}: {}\n", key, value));
                }
            }
        } else {
            details.push_str("Model Information: None\n");
        }

        details
    }

    fn format_messages_content(&self, height: u16) -> String {
        if self.chat_state.messages.is_empty() {
            return "No messages yet. Type a message and press Enter to send.".to_string();
        }

        // Convert all messages to lines for line-by-line scrolling
        let all_lines: Vec<String> = self.chat_state.messages
            .iter()
            .flat_map(|msg| {
                let role_prefix = match msg.role.as_str() {
                    "user" => "You: ",
                    "assistant" => "AI: ",
                    "system" => "System: ",
                    _ => "",
                };
                let full_text = format!("{}{}", role_prefix, msg.content);
                // Split by newlines and add empty line between messages
                let mut lines: Vec<String> = full_text.lines().map(|s| s.to_string()).collect();
                lines.push("".to_string()); // Empty line between messages
                lines
            })
            .collect();

        let viewport_height = height.saturating_sub(2) as usize; // Subtract borders
        let start_idx = self.chat_state.messages_scroll_offset.min(all_lines.len().saturating_sub(1));
        let end_idx = (start_idx + viewport_height).min(all_lines.len());

        if all_lines.is_empty() {
            return "No messages yet. Type a message and press Enter to send.".to_string();
        }

        all_lines[start_idx..end_idx].join("\n")
    }

    fn render_model_input_dialog(&self, area: Rect, buf: &mut Buffer) {
        // Create a centered dialog window
        let dialog_width = 60.min(area.width - 4);
        let dialog_height = 8.min(area.height - 4);
        let dialog_x = (area.width - dialog_width) / 2;
        let dialog_y = (area.height - dialog_height) / 2;
        
        let dialog_area = Rect::new(dialog_x, dialog_y, dialog_width, dialog_height);
        
        let input_text = format!("Model name: {}", self.chat_state.model_input);
        
        let dialog_paragraph = Paragraph::new(input_text)
            .block(
                Block::bordered()
                    .title("Set Model Name")
                    .title_alignment(Alignment::Center)
                    .border_type(BorderType::Rounded)
            )
            .fg(Color::Yellow)
            .bg(Color::Black)
            .centered();

        dialog_paragraph.render(dialog_area, buf);
    }
}
