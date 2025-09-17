use crate::event::{AppEvent, Event, EventHandler};
use crate::config::DataRobotConfig;
use crate::client::{DataRobotClient, Deployment};
use ratatui::{
    DefaultTerminal,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
};

#[derive(Debug, Clone, PartialEq)]
pub enum StatusFilter {
    Active,
    Inactive,
    All,
}

impl StatusFilter {
    pub fn next(&self) -> Self {
        match self {
            StatusFilter::Active => StatusFilter::Inactive,
            StatusFilter::Inactive => StatusFilter::All,
            StatusFilter::All => StatusFilter::Active,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            StatusFilter::Active => "active",
            StatusFilter::Inactive => "inactive",
            StatusFilter::All => "all",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TargetTypeFilter {
    All,
    Specific(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum SharingFilter {
    All,
    OnlyMine,
    Shared,
}

impl TargetTypeFilter {
    pub fn as_str(&self) -> String {
        match self {
            TargetTypeFilter::All => "all".to_string(),
            TargetTypeFilter::Specific(target_type) => target_type.clone(),
        }
    }
}

impl SharingFilter {
    pub fn next(&self) -> Self {
        match self {
            SharingFilter::All => SharingFilter::OnlyMine,
            SharingFilter::OnlyMine => SharingFilter::Shared,
            SharingFilter::Shared => SharingFilter::All,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SharingFilter::All => "all",
            SharingFilter::OnlyMine => "only-mine",
            SharingFilter::Shared => "shared",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SortMode {
    Alphabetical,
    TargetType,
    DeployedTime,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatMode {
    Browsing,
    Chat,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatInputMode {
    Insert,
    Normal,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatPane {
    Input,
    Messages,
    Logs,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatusMessageType {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ChatState {
    pub active_deployment: Option<Deployment>,
    pub messages: Vec<ChatMessage>,
    pub current_input: String,
    pub waiting_for_response: bool,
    pub input_mode: ChatInputMode,
    pub show_help: bool,
    pub show_logs: bool,
    pub logs: Vec<String>,
    pub logs_loading: bool,
    pub logs_error: Option<String>,
    pub logs_focused: bool,
    pub logs_scroll_offset: usize,
    pub logs_search_query: String,
    pub logs_search_mode: bool,
    pub logs_search_matches: Vec<usize>,
    pub logs_current_match: Option<usize>,
    // Pane management
    pub active_pane: ChatPane,
    pub messages_scroll_offset: usize,
    // Streaming state
    pub streaming_response: String,
    pub is_streaming: bool,
    // Model name input state
    pub model_name: String,
    pub model_input_mode: bool,
    pub model_input: String,
}

impl SortMode {
    pub fn next(&self) -> Self {
        match self {
            SortMode::Alphabetical => SortMode::TargetType,
            SortMode::TargetType => SortMode::DeployedTime,
            SortMode::DeployedTime => SortMode::Alphabetical,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SortMode::Alphabetical => "name",
            SortMode::TargetType => "type",
            SortMode::DeployedTime => "deployed",
        }
    }
}


/// Application.
#[derive(Debug)]
pub struct App {
    /// Is the application running?
    pub running: bool,
    /// Event handler.
    pub events: EventHandler,
    /// DataRobot configuration.
    pub config: DataRobotConfig,
    /// DataRobot client.
    pub client: DataRobotClient,
    /// Deployment fetching state.
    pub deployments: Vec<Deployment>,
    pub llm_deployments: Vec<Deployment>,
    pub pages_fetched: usize,
    pub total_pages: Option<usize>,
    pub deployments_loading: bool,
    pub deployments_error: Option<String>,
    /// Deployment selection state.
    pub selected_deployment_index: usize,
    /// Scroll offset for viewport.
    pub scroll_offset: usize,
    /// Viewport height for scrolling calculations.
    pub viewport_height: usize,
    /// Search state.
    pub search_mode: bool,
    pub search_query: String,
    pub filtered_deployments: Vec<Deployment>,
    pub using_filtered_results: bool,
    /// Status filter.
    pub status_filter: StatusFilter,
    /// Target type filter.
    pub target_type_filter: TargetTypeFilter,
    /// Sharing filter.
    pub sharing_filter: SharingFilter,
    /// Available target types.
    pub available_target_types: Vec<String>,
    /// Sort mode.
    pub sort_mode: SortMode,
    /// Vim navigation state for multi-character commands.
    pub vim_g_pressed: bool,
    /// Chat mode and state.
    pub chat_mode: ChatMode,
    pub chat_state: ChatState,
    /// Marked deployments for bulk operations
    pub marked_deployments: std::collections::HashSet<String>,
    /// Status messages for operations
    pub status_message: Option<String>,
    pub status_message_type: StatusMessageType,
}

impl App {
    /// Constructs a new instance of [`App`].
    pub fn new(config: DataRobotConfig) -> Self {
        let client = DataRobotClient::new(config.clone());
        
        // Try to load existing deployments from file
        let (deployments, llm_deployments, deployments_loading) = match DataRobotClient::load_deployments_from_file() {
            Ok(Some(deployments)) => {
                let llm_deployments = DataRobotClient::filter_llm_deployments(&deployments);
                (deployments, llm_deployments, false)
            }
            Ok(None) => {
                // No file exists, start with empty state and loading
                (Vec::new(), Vec::new(), true)
            }
            Err(e) => {
                eprintln!("Failed to load deployments from file: {}", e);
                (Vec::new(), Vec::new(), true)
            }
        };

        let mut app = Self {
            running: true,
            events: EventHandler::new(),
            config,
            client,
            deployments,
            llm_deployments,
            pages_fetched: 0,
            total_pages: None,
            deployments_loading,
            deployments_error: None,
            selected_deployment_index: 0,
            scroll_offset: 0,
            viewport_height: 20, // Default reasonable value
            search_mode: false,
            search_query: String::new(),
            filtered_deployments: Vec::new(),
            using_filtered_results: false,
            status_filter: StatusFilter::Active,
            target_type_filter: TargetTypeFilter::All,
            sharing_filter: SharingFilter::All,
            available_target_types: Vec::new(),
            sort_mode: SortMode::DeployedTime,
            vim_g_pressed: false,
            chat_mode: ChatMode::Browsing,
            chat_state: ChatState {
                active_deployment: None,
                messages: Vec::new(),
                current_input: String::new(),
                waiting_for_response: false,
                input_mode: ChatInputMode::Insert,
                show_help: false,
                show_logs: false,
                logs: Vec::new(),
                logs_loading: false,
                logs_error: None,
                logs_focused: false,
                logs_scroll_offset: 0,
                logs_search_query: String::new(),
                logs_search_mode: false,
                logs_search_matches: Vec::new(),
                logs_current_match: None,
                // Pane management
                active_pane: ChatPane::Input,
                messages_scroll_offset: 0,
                // Streaming state
                streaming_response: String::new(),
                is_streaming: false,
                // Model name input state
                model_name: "datarobot-deployed-llm".to_string(),
                model_input_mode: false,
                model_input: String::new(),
            },
            marked_deployments: std::collections::HashSet::new(),
            status_message: None,
            status_message_type: StatusMessageType::Info,
        };

        // Load saved model name
        if let Err(e) = app.load_model_name() {
            app.set_status_message(
                format!("Failed to load model name: {}", e),
                StatusMessageType::Error
            );
        }

        app
    }

    /// Start background deployment fetching.
    pub fn start_deployment_fetching(&self) {
        let client = self.client.clone();
        let event_sender = self.events.get_sender();
        
        tokio::spawn(async move {
            // First test connectivity
            match client.test_connectivity().await {
                Ok(_) => {
                    // Create a separate sender for progress updates that wraps events in Event::App
                    let (progress_sender, mut progress_receiver) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
                    
                    // Forward progress events to the main event loop
                    let event_sender_clone = event_sender.clone();
                    tokio::spawn(async move {
                        while let Some(app_event) = progress_receiver.recv().await {
                            let _ = event_sender_clone.send(crate::event::Event::App(app_event));
                        }
                    });
                    
                    match client.get_all_deployments_with_progress(progress_sender).await {
                        Ok(deployments) => {
                            let _ = event_sender.send(crate::event::Event::App(
                                AppEvent::DeploymentFetchComplete { deployments }
                            ));
                        }
                        Err(e) => {
                            eprintln!("Failed to fetch deployments after connectivity test passed: {}", e);
                            // Fallback to mock data
                            let mock_deployments = crate::client::DataRobotClient::create_mock_deployments();
                            let _ = event_sender.send(crate::event::Event::App(
                                AppEvent::DeploymentFetchComplete { deployments: mock_deployments }
                            ));
                        }
                    }
                }
                Err(e) => {
                    eprintln!("✗ DataRobot connectivity test failed: {}", e);
                    
                    // Use mock data for development/testing
                    eprintln!("Using mock deployments for testing");
                    
                    // Simulate progress updates
                    let mock_deployments = crate::client::DataRobotClient::create_mock_deployments();
                    
                    // Send progress updates (simulate 1 page)
                    let _ = event_sender.send(crate::event::Event::App(
                        AppEvent::DeploymentFetchProgress { pages_fetched: 1, total_pages: Some(1) }
                    ));
                    tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
                    
                    let _ = event_sender.send(crate::event::Event::App(
                        AppEvent::DeploymentFetchComplete { deployments: mock_deployments }
                    ));
                }
            }
        });
    }

    /// Run the application's main loop.
    pub async fn run(mut self, mut terminal: DefaultTerminal) -> color_eyre::Result<()> {
        // Start fetching deployments in the background
        self.start_deployment_fetching();
        
        while self.running {
            terminal.draw(|frame| {
                let area = frame.area();
                // Clear the entire area first to prevent leftover characters
                frame.render_widget(ratatui::widgets::Clear, area);
                // Calculate list area height (same logic as in ui.rs)
                let list_height = area.height.saturating_sub(5 + 3 + 3); // header + progress + footer
                self.update_viewport_height(list_height);
                frame.render_widget(&self, area);
            })?;
            match self.events.next().await? {
                Event::Tick => self.tick(),
                Event::Crossterm(event) => match event {
                    crossterm::event::Event::Key(key_event) => self.handle_key_events(key_event)?,
                    _ => {}
                },
                Event::App(app_event) => match app_event {
                    AppEvent::Quit => self.quit(),
                    AppEvent::NavigateUp => self.navigate_up(),
                    AppEvent::NavigateDown => self.navigate_down(),
                    AppEvent::NavigateTop => self.navigate_top(),
                    AppEvent::NavigateBottom => self.navigate_bottom(),
                    AppEvent::PageUp => self.page_up(),
                    AppEvent::PageDown => self.page_down(),
                    AppEvent::ToggleStatusFilter => self.toggle_status_filter(),
                    AppEvent::ToggleTargetTypeFilter => self.toggle_target_type_filter(),
                    AppEvent::ToggleSharingFilter => self.toggle_sharing_filter(),
                    AppEvent::ToggleSortMode => self.toggle_sort_mode(),
                    AppEvent::OpenDeployment => self.open_deployment(),
                    AppEvent::RefreshDeployments => self.refresh_deployments(),
                    AppEvent::StartSearch => self.start_search(),
                    AppEvent::ExitSearchKeepFilter => self.exit_search_keep_filter(),
                    AppEvent::ExitSearchRevertFilter => self.exit_search_revert_filter(),
                    AppEvent::SearchInput { character } => self.add_to_search(character),
                    AppEvent::SearchBackspace => self.remove_from_search(),
                    AppEvent::DeploymentFetchProgress { pages_fetched, total_pages } => {
                        self.pages_fetched = pages_fetched;
                        self.total_pages = total_pages;
                    }
                    AppEvent::DeploymentFetchComplete { deployments } => {
                        // Save all deployments to JSON file
                        if let Err(e) = crate::client::DataRobotClient::save_deployments_to_file(&deployments) {
                            eprintln!("Failed to save deployments: {}", e);
                        }

                        // Try to preserve the current selection
                        let currently_selected = self.get_selected_deployment();
                        
                        // Filter for LLM deployments
                        let llm_deployments = crate::client::DataRobotClient::filter_llm_deployments(&deployments);
                        self.deployments = deployments;
                        self.llm_deployments = llm_deployments;
                        self.deployments_loading = false;
                        
                        // Try to restore selection by finding the same deployment ID
                        if let Some(selected_deployment) = currently_selected {
                            let active_deployments = self.get_active_deployments();
                            if let Some(new_index) = active_deployments.iter().position(|d| d.id == selected_deployment.id) {
                                self.selected_deployment_index = new_index;
                            } else {
                                // If the previously selected deployment is no longer available,
                                // try to stay at the same index if possible
                                let max_index = active_deployments.len().saturating_sub(1);
                                self.selected_deployment_index = self.selected_deployment_index.min(max_index);
                            }
                        }
                    }
                    AppEvent::DeploymentFetchError { error } => {
                        self.deployments_loading = false;
                        self.deployments_error = Some(error);
                    }
                    AppEvent::EnterChat => self.enter_chat(),
                    AppEvent::ExitChat => self.exit_chat(),
                    AppEvent::SendMessage => self.send_message(),
                    AppEvent::ChatInput { character } => self.add_to_chat_input(character),
                    AppEvent::ChatBackspace => self.remove_from_chat_input(),
                    AppEvent::EnterNormalMode => self.enter_normal_mode(),
                    AppEvent::EnterInsertMode => self.enter_insert_mode(),
                    AppEvent::ToggleHelp => self.toggle_help(),
                    AppEvent::ToggleLogs => self.toggle_logs(),
                    AppEvent::LogsFetched { logs } => self.handle_logs_fetched(logs),
                    AppEvent::LogsError { error } => self.handle_logs_error(error),
                    AppEvent::LogsScrollUp => self.logs_scroll_up(),
                    AppEvent::LogsScrollDown => self.logs_scroll_down(),
                    AppEvent::LogsScrollTop => self.logs_scroll_top(),
                    AppEvent::LogsScrollBottom => self.logs_scroll_bottom(),
                    AppEvent::LogsStartSearch => self.logs_start_search(),
                    AppEvent::LogsConfirmSearch => self.logs_confirm_search(),
                    AppEvent::LogsExitSearch => self.logs_exit_search(),
                    AppEvent::LogsSearchInput { character } => self.logs_add_to_search(character),
                    AppEvent::LogsSearchBackspace => self.logs_remove_from_search(),
                    AppEvent::LogsNextMatch => self.logs_next_match(),
                    AppEvent::LogsPrevMatch => self.logs_prev_match(),
                    AppEvent::NextPane => self.next_pane(),
                    AppEvent::PrevPane => self.prev_pane(),
                    AppEvent::MessagesScrollUp => self.messages_scroll_up(),
                    AppEvent::MessagesScrollDown => self.messages_scroll_down(),
                    AppEvent::MessagesScrollTop => self.messages_scroll_top(),
                    AppEvent::MessagesScrollBottom => self.messages_scroll_bottom(),
                    AppEvent::ChatResponse { response } => self.handle_chat_response(response),
                    AppEvent::ChatError { error } => self.handle_chat_error(error),
                    AppEvent::ChatStreamChunk { content } => self.handle_chat_stream_chunk(content),
                    AppEvent::ChatStreamComplete => self.handle_chat_stream_complete(),
                    AppEvent::ChatStreamError { error } => self.handle_chat_stream_error(error),
                    AppEvent::StartModelInput => self.start_model_input(),
                    AppEvent::ExitModelInput => self.exit_model_input(),
                    AppEvent::ModelInput { character } => self.add_to_model_input(character),
                    AppEvent::ModelInputBackspace => self.remove_from_model_input(),
                    AppEvent::ModelInputConfirm => self.confirm_model_input(),
                    AppEvent::ToggleMarkDeployment => self.toggle_mark_deployment(),
                    AppEvent::DeactivateDeployment => self.deactivate_deployment(),
                    AppEvent::DeleteDeployment => self.delete_deployment(),
                    AppEvent::BulkDeactivateMarked => self.bulk_deactivate_marked(),
                    AppEvent::BulkDeleteMarked => self.bulk_delete_marked(),
                    AppEvent::RemoveDeployment { deployment_id } => self.remove_deployment_from_state(&deployment_id),
                    AppEvent::DeploymentOperationSuccess { message } => self.set_status_message(message, StatusMessageType::Success),
                    AppEvent::DeploymentOperationError { message } => self.set_status_message(message, StatusMessageType::Error),
                },
            }
        }
        Ok(())
    }

    /// Handles the key events and updates the state of [`App`].
    pub fn handle_key_events(&mut self, key_event: KeyEvent) -> color_eyre::Result<()> {
        match self.chat_mode {
            ChatMode::Chat => {
                // Handle keys in chat mode based on active pane and input mode
                if self.chat_state.model_input_mode {
                    // Handle keys in model input mode
                    match key_event.code {
                        KeyCode::Esc => self.events.send(AppEvent::ExitModelInput),
                        KeyCode::Enter => self.events.send(AppEvent::ModelInputConfirm),
                        KeyCode::Backspace => self.events.send(AppEvent::ModelInputBackspace),
                        KeyCode::Char(c) => self.events.send(AppEvent::ModelInput { character: c }),
                        _ => {}
                    }
                } else {
                    match self.chat_state.active_pane {
                        ChatPane::Input => {
                            match self.chat_state.input_mode {
                            ChatInputMode::Insert => {
                                match key_event.code {
                                    KeyCode::Tab => self.events.send(AppEvent::NextPane),
                                    KeyCode::Esc => self.events.send(AppEvent::EnterNormalMode),
                                    KeyCode::Enter => {
                                        if !self.chat_state.current_input.trim().is_empty() {
                                            self.events.send(AppEvent::SendMessage);
                                        }
                                    }
                                    KeyCode::Backspace => self.events.send(AppEvent::ChatBackspace),
                                    KeyCode::Char('?') => self.events.send(AppEvent::ToggleHelp),
                                    KeyCode::Char(c) => self.events.send(AppEvent::ChatInput { character: c }),
                                    _ => {}
                                }
                            }
                            ChatInputMode::Normal => {
                                match key_event.code {
                                    KeyCode::Tab => self.events.send(AppEvent::NextPane),
                                    KeyCode::Char('i') => self.events.send(AppEvent::EnterInsertMode),
                                    KeyCode::Char('a') => self.events.send(AppEvent::EnterInsertMode),
                                    KeyCode::Char('q') => self.events.send(AppEvent::ExitChat),
                                    KeyCode::Char('h') => self.events.send(AppEvent::ChatBackspace),
                                    KeyCode::Char('x') => self.events.send(AppEvent::ChatBackspace),
                                    KeyCode::Char('?') => self.events.send(AppEvent::ToggleHelp),
                                    KeyCode::Char('l') => self.events.send(AppEvent::ToggleLogs),
                                    KeyCode::Char('m') => self.events.send(AppEvent::StartModelInput),
                                    _ => {}
                                }
                            }
                        }
                    }
                    ChatPane::Messages => {
                        match key_event.code {
                            KeyCode::Tab => self.events.send(AppEvent::NextPane),
                            KeyCode::Char('j') => self.events.send(AppEvent::MessagesScrollDown),
                            KeyCode::Char('k') => self.events.send(AppEvent::MessagesScrollUp),
                            KeyCode::Char('g') => {
                                if self.vim_g_pressed {
                                    self.vim_g_pressed = false;
                                    self.events.send(AppEvent::MessagesScrollTop);
                                } else {
                                    self.vim_g_pressed = true;
                                }
                            }
                            KeyCode::Char('G') => self.events.send(AppEvent::MessagesScrollBottom),
                            KeyCode::Char('i') => {
                                self.chat_state.active_pane = ChatPane::Input;
                                self.events.send(AppEvent::EnterInsertMode);
                            }
                            KeyCode::Char('q') => self.events.send(AppEvent::ExitChat),
                            KeyCode::Char('?') => self.events.send(AppEvent::ToggleHelp),
                            KeyCode::Char('l') => self.events.send(AppEvent::ToggleLogs),
                            KeyCode::Char('m') => self.events.send(AppEvent::StartModelInput),
                            _ => {}
                        }
                    }
                    ChatPane::Logs => {
                        if self.chat_state.logs_search_mode {
                            // Handle keys when in logs search mode
                            match key_event.code {
                                KeyCode::Tab => self.events.send(AppEvent::NextPane),
                                KeyCode::Esc => self.events.send(AppEvent::LogsExitSearch),
                                KeyCode::Enter => self.events.send(AppEvent::LogsConfirmSearch),
                                KeyCode::Backspace => self.events.send(AppEvent::LogsSearchBackspace),
                                KeyCode::Char(c) => self.events.send(AppEvent::LogsSearchInput { character: c }),
                                _ => {}
                            }
                        } else {
                            // Handle keys when logs panel is focused
                            match key_event.code {
                                KeyCode::Tab => self.events.send(AppEvent::NextPane),
                                KeyCode::Char('j') => self.events.send(AppEvent::LogsScrollDown),
                                KeyCode::Char('k') => self.events.send(AppEvent::LogsScrollUp),
                                KeyCode::Char('g') => {
                                    if self.vim_g_pressed {
                                        self.vim_g_pressed = false;
                                        self.events.send(AppEvent::LogsScrollTop);
                                    } else {
                                        self.vim_g_pressed = true;
                                    }
                                }
                                KeyCode::Char('G') => self.events.send(AppEvent::LogsScrollBottom),
                                KeyCode::Char('/') => self.events.send(AppEvent::LogsStartSearch),
                                KeyCode::Char('n') => {
                                    // Only allow n/N if we have confirmed search results
                                    if self.chat_state.logs_current_match.is_some() {
                                        self.events.send(AppEvent::LogsNextMatch);
                                    }
                                }
                                KeyCode::Char('N') => {
                                    // Only allow n/N if we have confirmed search results
                                    if self.chat_state.logs_current_match.is_some() {
                                        self.events.send(AppEvent::LogsPrevMatch);
                                    }
                                }
                                KeyCode::Char('i') => {
                                    self.chat_state.active_pane = ChatPane::Input;
                                    self.events.send(AppEvent::EnterInsertMode);
                                }
                                KeyCode::Char('q') => self.events.send(AppEvent::ExitChat),
                                KeyCode::Char('?') => self.events.send(AppEvent::ToggleHelp),
                                _ => {}
                            }
                        }
                    }
                }
                }
            }
            ChatMode::Browsing => {
                if self.search_mode {
            // Handle keys in search mode
        match key_event.code {
                KeyCode::Esc => self.events.send(AppEvent::ExitSearchRevertFilter),
                KeyCode::Enter => self.events.send(AppEvent::ExitSearchKeepFilter),
                KeyCode::Backspace => self.events.send(AppEvent::SearchBackspace),
                // Navigation in search mode - check Ctrl variants first
                KeyCode::Char('j') if key_event.modifiers == KeyModifiers::CONTROL => {
                    self.events.send(AppEvent::NavigateDown)
                }
                KeyCode::Char('k') if key_event.modifiers == KeyModifiers::CONTROL => {
                    self.events.send(AppEvent::NavigateUp)
                }
                KeyCode::Up | KeyCode::Char('k') => self.events.send(AppEvent::NavigateUp),
                KeyCode::Down | KeyCode::Char('j') => self.events.send(AppEvent::NavigateDown),
                KeyCode::Char(c) => self.events.send(AppEvent::SearchInput { character: c }),
                _ => {}
            }
        } else {
            // Handle keys in normal mode
            match key_event.code {
                KeyCode::Char('q') => self.events.send(AppEvent::Quit),
            KeyCode::Char('c' | 'C') if key_event.modifiers == KeyModifiers::CONTROL => {
                self.events.send(AppEvent::Quit)
            }
                // Arrow keys and vim navigation
                KeyCode::Up | KeyCode::Char('k') => self.events.send(AppEvent::NavigateUp),
                KeyCode::Down | KeyCode::Char('j') => self.events.send(AppEvent::NavigateDown),
                // Vim navigation - multi-character commands
                KeyCode::Char('g') => {
                    if self.vim_g_pressed {
                        // Second 'g' - go to top
                        self.vim_g_pressed = false;
                        self.events.send(AppEvent::NavigateTop);
                    } else {
                        // First 'g' - set flag and wait for next character
                        self.vim_g_pressed = true;
                    }
                }
                KeyCode::Char('G') => self.events.send(AppEvent::NavigateBottom),
                // Page up/down
                KeyCode::Char('u') if key_event.modifiers == KeyModifiers::CONTROL => {
                    self.events.send(AppEvent::PageUp)
                }
                KeyCode::Char('d') if key_event.modifiers == KeyModifiers::CONTROL => {
                    self.events.send(AppEvent::PageDown)
                }
                // Filter commands
                KeyCode::Char('A') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::ToggleStatusFilter);
                }
                KeyCode::Char('T') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::ToggleTargetTypeFilter);
                }
                KeyCode::Char('H') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::ToggleSharingFilter);
                }
                KeyCode::Char('S') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::ToggleSortMode);
                }
                // Action commands
                KeyCode::Char('o') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::OpenDeployment);
                }
                KeyCode::Enter => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::EnterChat);
                }
                // Refresh command
                KeyCode::Char('r') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::RefreshDeployments);
                }
                // Search commands
                KeyCode::Char('/') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::StartSearch);
                }
                // Mark/unmark deployment
                KeyCode::Char('m') => {
                    self.vim_g_pressed = false;
                    self.events.send(AppEvent::ToggleMarkDeployment);
                }
                // Deactivate deployment
                KeyCode::Char('D') => {
                    self.vim_g_pressed = false;
                    if !self.marked_deployments.is_empty() {
                        self.events.send(AppEvent::BulkDeactivateMarked);
                    } else {
                        self.events.send(AppEvent::DeactivateDeployment);
                    }
                }
                // Delete deployment
                KeyCode::Char('X') => {
                    self.vim_g_pressed = false;
                    if !self.marked_deployments.is_empty() {
                        self.events.send(AppEvent::BulkDeleteMarked);
                    } else {
                        self.events.send(AppEvent::DeleteDeployment);
                    }
                }
                // Clear status message
                KeyCode::Char('c') => {
                    self.vim_g_pressed = false;
                    self.clear_status_message();
                }
                // Any other character resets vim_g_pressed state
                KeyCode::Char(_) => {
                    self.vim_g_pressed = false;
                }
            _ => {}
            }
        }
    }
}
        Ok(())
    }

    /// Handles the tick event of the terminal.
    ///
    /// The tick event is where you can update the state of your application with any logic that
    /// needs to be updated at a fixed frame rate. E.g. polling a server, updating an animation.
    pub fn tick(&self) {}

    /// Set running to false to quit the application.
    pub fn quit(&mut self) {
        self.running = false;
    }

    pub fn navigate_up(&mut self) {
        let deployments = self.get_active_deployments();
        if !deployments.is_empty() {
            self.selected_deployment_index = self.selected_deployment_index.saturating_sub(1);
            self.update_scroll(self.viewport_height);
        }
    }

    pub fn navigate_down(&mut self) {
        let deployments = self.get_active_deployments();
        if !deployments.is_empty() && self.selected_deployment_index < deployments.len() - 1 {
            self.selected_deployment_index += 1;
            self.update_scroll(self.viewport_height);
        }
    }

    pub fn navigate_top(&mut self) {
        self.selected_deployment_index = 0;
        self.update_scroll(self.viewport_height);
    }

    pub fn navigate_bottom(&mut self) {
        let deployments = self.get_active_deployments();
        if !deployments.is_empty() {
            self.selected_deployment_index = deployments.len() - 1;
            self.update_scroll(self.viewport_height);
        }
    }

    pub fn page_up(&mut self) {
        let deployments = self.get_active_deployments();
        if !deployments.is_empty() {
            // Jump up by approximately half a page (10 items)
            let page_size = 10;
            self.selected_deployment_index = self.selected_deployment_index.saturating_sub(page_size);
            self.update_scroll(self.viewport_height);
        }
    }

    pub fn page_down(&mut self) {
        let deployments = self.get_active_deployments();
        if !deployments.is_empty() {
            // Jump down by approximately half a page (10 items)
            let page_size = 10;
            let max_index = deployments.len() - 1;
            self.selected_deployment_index = (self.selected_deployment_index + page_size).min(max_index);
            self.update_scroll(self.viewport_height);
        }
    }

    pub fn get_selected_deployment(&self) -> Option<Deployment> {
        let deployments = self.get_active_deployments();
        deployments.get(self.selected_deployment_index).cloned()
    }

    /// Get the currently active deployment list (filtered or all deployments)
    pub fn get_active_deployments(&self) -> Vec<Deployment> {
        let base_deployments = if self.search_mode || self.using_filtered_results {
            &self.filtered_deployments
        } else {
            &self.deployments
        };

        // Apply status and target type filters, then sort
        self.apply_filters_and_sort(base_deployments)
    }

    pub fn start_search(&mut self) {
        self.search_mode = true;
        self.search_query.clear();
        self.filtered_deployments = self.deployments.clone();
        self.using_filtered_results = false;
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    pub fn exit_search_keep_filter(&mut self) {
        self.search_mode = false;
        self.search_query.clear();
        self.using_filtered_results = !self.filtered_deployments.is_empty();
        // Keep current selection and filtered deployments
    }

    pub fn exit_search_revert_filter(&mut self) {
        self.search_mode = false;
        self.search_query.clear();
        self.filtered_deployments.clear();
        self.using_filtered_results = false;
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    pub fn add_to_search(&mut self, character: char) {
        self.search_query.push(character);
        self.update_filter();
    }

    pub fn remove_from_search(&mut self) {
        self.search_query.pop();
        self.update_filter();
    }

    fn update_filter(&mut self) {
        if self.search_query.is_empty() {
            self.filtered_deployments = self.deployments.clone();
        } else {
            let query = self.search_query.to_lowercase();
            self.filtered_deployments = self.deployments
                .iter()
                .filter(|deployment| {
                    deployment.label.to_lowercase().contains(&query)
                        || deployment.description
                            .as_ref()
                            .map_or(false, |desc| desc.to_lowercase().contains(&query))
                        || deployment.id.to_lowercase().contains(&query)
                })
                .cloned()
                .collect();
        }
        
        // Reset selection index when filter changes
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    pub fn toggle_status_filter(&mut self) {
        self.status_filter = self.status_filter.next();
        // Reset selection index when filter changes
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    pub fn toggle_target_type_filter(&mut self) {
        // Update available target types if needed
        self.update_available_target_types();
        
        // Cycle through available target types
        match &self.target_type_filter {
            TargetTypeFilter::All => {
                // Go to first specific target type, or stay at All if none available
                if let Some(first_type) = self.available_target_types.first() {
                    self.target_type_filter = TargetTypeFilter::Specific(first_type.clone());
                }
            }
            TargetTypeFilter::Specific(current_type) => {
                // Find current index and go to next, or back to All if at the end
                if let Some(current_index) = self.available_target_types.iter().position(|t| t == current_type) {
                    if current_index + 1 < self.available_target_types.len() {
                        let next_type = self.available_target_types[current_index + 1].clone();
                        self.target_type_filter = TargetTypeFilter::Specific(next_type);
                    } else {
                        self.target_type_filter = TargetTypeFilter::All;
                    }
                } else {
                    // Current type not found, go back to All
                    self.target_type_filter = TargetTypeFilter::All;
                }
            }
        }
        
        // Reset selection index when filter changes
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    pub fn toggle_sharing_filter(&mut self) {
        self.sharing_filter = self.sharing_filter.next();
        // Reset selection index when filter changes
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    /// Determine if a deployment is likely shared based on heuristics
    fn is_deployment_shared(&self, deployment: &Deployment) -> bool {
        // Check description for sharing indicators
        if let Some(ref description) = deployment.description {
            let description_lower = description.to_lowercase();
            // Look for keywords that indicate sharing
            if description_lower.contains("shared") || 
               description_lower.contains("demo") ||
               description_lower.contains("team") ||
               description_lower.contains("collaborative") ||
               description_lower.contains("public") {
                return true;
            }
        }
        
        // Check if deployment name suggests it's shared
        let label_lower = deployment.label.to_lowercase();
        if label_lower.contains("demo") ||
           label_lower.contains("shared") ||
           label_lower.contains("team") ||
           label_lower.contains("public") {
            return true;
        }
        
        // Check if it's a DataRobot demo deployment (often shared)
        if deployment.label.starts_with("DRDemo_") || 
           deployment.label.starts_with("Demo :") {
            return true;
        }
        
        false
    }

    pub fn toggle_sort_mode(&mut self) {
        self.sort_mode = self.sort_mode.next();
        // Reset selection index when sort changes
        self.selected_deployment_index = 0;
        self.reset_scroll();
    }

    fn update_available_target_types(&mut self) {
        let mut target_types: Vec<String> = self.deployments
            .iter()
            .filter_map(|deployment| {
                deployment.model
                    .as_ref()?
                    .get("targetType")?
                    .as_str()
                    .map(|s| s.to_string())
            })
            .collect();
        
        target_types.sort();
        target_types.dedup();
        self.available_target_types = target_types;
    }

    pub fn open_deployment(&self) {
        if let Some(deployment) = self.get_selected_deployment() {
            let deployment_url = self.get_deployment_url(&deployment.id);
            
            // Try to open the URL in the default browser
            if let Err(e) = open::that(&deployment_url) {
                eprintln!("Failed to open deployment URL {}: {}", deployment_url, e);
            } else {
                eprintln!("Opened deployment in browser: {}", deployment_url);
            }
        }
    }

    pub fn get_deployment_url(&self, deployment_id: &str) -> String {
        // Remove api/v2/ from the end of the endpoint
        let base_url = self.config.endpoint
            .trim_end_matches('/')
            .trim_end_matches("/api/v2")
            .trim_end_matches("/api/v2/");
        
        format!("{}/console-nextgen/deployments/{}/overview", base_url, deployment_id)
    }

    pub fn refresh_deployments(&mut self) {
        // Set loading state
        self.deployments_loading = true;
        self.deployments_error = None;
        self.pages_fetched = 0;
        self.total_pages = None;
        
        // Start background fetching
        self.start_deployment_fetching();
    }

    /// Update scroll offset to ensure selected item is visible
    pub fn update_scroll(&mut self, viewport_height: usize) {
        let deployments = self.get_active_deployments();
        if deployments.is_empty() {
            self.scroll_offset = 0;
            return;
        }

        let selected = self.selected_deployment_index;
        
        // If selected item is above the viewport, scroll up to it
        if selected < self.scroll_offset {
            self.scroll_offset = selected;
        }
        // If selected item is below the viewport, scroll down to show it
        else if selected >= self.scroll_offset + viewport_height {
            self.scroll_offset = selected.saturating_sub(viewport_height.saturating_sub(1));
        }
    }

    /// Reset scroll offset (used when filter changes)
    pub fn reset_scroll(&mut self) {
        self.scroll_offset = 0;
    }

    /// Update viewport height and recalculate scroll
    pub fn update_viewport_height(&mut self, height: u16) {
        let new_viewport_height = height.saturating_sub(2) as usize; // Subtract borders
        if self.viewport_height != new_viewport_height {
            self.viewport_height = new_viewport_height;
            self.update_scroll(self.viewport_height);
        }
    }

    fn apply_filters_and_sort(&self, deployments: &[Deployment]) -> Vec<Deployment> {
        let mut filtered: Vec<Deployment> = deployments
            .iter()
            .filter(|deployment| {
                // Apply status filter
                let status_match = match self.status_filter {
                    StatusFilter::All => true,
                    StatusFilter::Active => deployment.status == "active",
                    StatusFilter::Inactive => deployment.status != "active",
                };
                
                // Apply target type filter
                let target_type_match = match &self.target_type_filter {
                    TargetTypeFilter::All => true,
                    TargetTypeFilter::Specific(target_type) => {
                        deployment.model
                            .as_ref()
                            .and_then(|m| m.get("targetType"))
                            .and_then(|t| t.as_str())
                            .map_or(false, |t| t == target_type)
                    }
                };
                
                // Apply sharing filter
                let sharing_match = match self.sharing_filter {
                    SharingFilter::All => true,
                    SharingFilter::OnlyMine => !self.is_deployment_shared(deployment),
                    SharingFilter::Shared => self.is_deployment_shared(deployment),
                };
                
                status_match && target_type_match && sharing_match
            })
            .cloned()
            .collect();

        // Apply sorting
        self.sort_deployments(&mut filtered);
        filtered
    }

    fn sort_deployments(&self, deployments: &mut Vec<Deployment>) {
        match self.sort_mode {
            SortMode::Alphabetical => {
                deployments.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
            }
            SortMode::TargetType => {
                deployments.sort_by(|a, b| {
                    let a_type = a.model
                        .as_ref()
                        .and_then(|m| m.get("targetType"))
                        .and_then(|t| t.as_str())
                        .unwrap_or("Unknown");
                    let b_type = b.model
                        .as_ref()
                        .and_then(|m| m.get("targetType"))
                        .and_then(|t| t.as_str())
                        .unwrap_or("Unknown");
                    a_type.cmp(&b_type).then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
                });
            }
            SortMode::DeployedTime => {
                deployments.sort_by(|a, b| {
                    let a_deployed = a.model
                        .as_ref()
                        .and_then(|m| m.get("deployedAt"))
                        .and_then(|t| t.as_str())
                        .unwrap_or("");
                    let b_deployed = b.model
                        .as_ref()
                        .and_then(|m| m.get("deployedAt"))
                        .and_then(|t| t.as_str())
                        .unwrap_or("");
                    
                    // Sort by deployed time descending (most recent first), then by name
                    b_deployed.cmp(a_deployed).then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
                });
            }
        }
    }

    // Chat mode methods
    pub fn enter_chat(&mut self) {
        if let Some(deployment) = self.get_selected_deployment() {
            // Check if this is a text generation or agentic workflow model
            let supports_chat = deployment.model
                .as_ref()
                .and_then(|m| m.get("targetType"))
                .and_then(|t| t.as_str())
                .map(|t| t == "TextGeneration" || t == "AgenticWorkflow")
                .unwrap_or(false);
            
            if supports_chat {
                self.chat_mode = ChatMode::Chat;
                self.chat_state.active_deployment = Some(deployment);
                self.chat_state.current_input.clear();
                self.chat_state.messages.clear();
                self.chat_state.waiting_for_response = false;
                self.chat_state.input_mode = ChatInputMode::Insert;
                self.chat_state.show_help = false;
                self.chat_state.show_logs = false;
                self.chat_state.logs.clear();
                self.chat_state.logs_loading = false;
                self.chat_state.logs_error = None;
                self.chat_state.logs_focused = false;
                self.chat_state.logs_scroll_offset = 0;
                self.chat_state.logs_search_query.clear();
                self.chat_state.logs_search_mode = false;
                self.chat_state.logs_search_matches.clear();
                self.chat_state.logs_current_match = None;
            }
        }
    }

    pub fn exit_chat(&mut self) {
        self.chat_mode = ChatMode::Browsing;
        self.chat_state.active_deployment = None;
        self.chat_state.current_input.clear();
        self.chat_state.messages.clear();
        self.chat_state.waiting_for_response = false;
        self.chat_state.input_mode = ChatInputMode::Insert;
        self.chat_state.show_help = false;
        self.chat_state.show_logs = false;
        self.chat_state.logs.clear();
        self.chat_state.logs_loading = false;
        self.chat_state.logs_error = None;
        self.chat_state.logs_focused = false;
        self.chat_state.logs_scroll_offset = 0;
        self.chat_state.logs_search_query.clear();
        self.chat_state.logs_search_mode = false;
        self.chat_state.logs_search_matches.clear();
        self.chat_state.logs_current_match = None;
    }

    pub fn add_to_chat_input(&mut self, character: char) {
        self.chat_state.current_input.push(character);
    }

    pub fn remove_from_chat_input(&mut self) {
        self.chat_state.current_input.pop();
    }

    pub fn enter_normal_mode(&mut self) {
        self.chat_state.input_mode = ChatInputMode::Normal;
    }

    pub fn enter_insert_mode(&mut self) {
        self.chat_state.input_mode = ChatInputMode::Insert;
    }

    pub fn toggle_help(&mut self) {
        self.chat_state.show_help = !self.chat_state.show_help;
    }

    pub fn toggle_logs(&mut self) {
        self.chat_state.show_logs = !self.chat_state.show_logs;
        if self.chat_state.show_logs {
            self.chat_state.logs_focused = true;
            self.chat_state.active_pane = ChatPane::Logs;
            if self.chat_state.logs.is_empty() && !self.chat_state.logs_loading {
                self.fetch_logs();
            }
        } else {
            self.chat_state.logs_focused = false;
            // If we're closing logs and we were on the logs pane, go back to input
            if self.chat_state.active_pane == ChatPane::Logs {
                self.chat_state.active_pane = ChatPane::Input;
            }
        }
    }

    pub fn fetch_logs(&mut self) {
        if let Some(ref deployment) = self.chat_state.active_deployment {
            self.chat_state.logs_loading = true;
            self.chat_state.logs_error = None;
            
            let client = self.client.clone();
            let deployment_id = deployment.id.clone();
            let event_sender = self.events.get_sender();
            
            tokio::spawn(async move {
                match client.get_deployment_logs(&deployment_id).await {
                    Ok(logs) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::LogsFetched { logs }
                        ));
                    }
                    Err(e) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::LogsError { error: e.to_string() }
                        ));
                    }
                }
            });
        }
    }

    pub fn send_message(&mut self) {
        if self.chat_state.waiting_for_response {
            return; // Don't send if already waiting for a response
        }

        let message_content = if self.chat_state.current_input.trim().is_empty() {
            "Hello! This is a test message to verify the deployment is working correctly.".to_string()
        } else {
            self.chat_state.current_input.clone()
        };

        // Add user message to chat
        self.chat_state.messages.push(ChatMessage {
            role: "user".to_string(),
            content: message_content.clone(),
        });

        // Auto-scroll to the new message (approximately centered)
        self.scroll_to_new_message(20); // Default viewport height

        // Clear input
        self.chat_state.current_input.clear();
        self.chat_state.waiting_for_response = true;

        // Send message to deployment with full conversation history
        if let Some(ref deployment) = self.chat_state.active_deployment {
            let client = self.client.clone();
            let deployment_id = deployment.id.clone();
            let messages = self.chat_state.messages.clone(); // Send full conversation history
            let event_sender = self.events.get_sender();
            
            // Set streaming state
            self.chat_state.is_streaming = true;
            self.chat_state.streaming_response.clear();
            
            let model_name = self.chat_state.model_name.clone();
            tokio::spawn(async move {
                match client.send_chat_message_streaming(&deployment_id, &messages, event_sender.clone(), &model_name).await {
                    Ok(()) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::ChatStreamComplete
                        ));
                    }
                    Err(e) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::ChatStreamError { error: e.to_string() }
                        ));
                    }
                }
            });
        }
    }

    pub fn handle_chat_response(&mut self, response: String) {
        self.chat_state.waiting_for_response = false;
        self.chat_state.messages.push(ChatMessage {
            role: "assistant".to_string(),
            content: response,
        });
        // Auto-scroll to the new response
        self.scroll_to_new_message(20); // Default viewport height
    }

    pub fn handle_chat_error(&mut self, error: String) {
        self.chat_state.waiting_for_response = false;
        self.chat_state.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format!("Error: {}", error),
        });
        // Auto-scroll to the error message
        self.scroll_to_new_message(20); // Default viewport height
    }

    pub fn handle_chat_stream_chunk(&mut self, content: String) {
        self.chat_state.streaming_response.push_str(&content);
        // Auto-scroll to show the streaming response
        self.scroll_to_new_message(20); // Default viewport height
    }

    pub fn handle_chat_stream_complete(&mut self) {
        self.chat_state.waiting_for_response = false;
        self.chat_state.is_streaming = false;
        
        // Add the complete streaming response as a message
        if !self.chat_state.streaming_response.trim().is_empty() {
            self.chat_state.messages.push(ChatMessage {
                role: "assistant".to_string(),
                content: self.chat_state.streaming_response.clone(),
            });
        }
        
        // Clear the streaming response
        self.chat_state.streaming_response.clear();
        
        // Auto-scroll to the new response
        self.scroll_to_new_message(20); // Default viewport height
    }

    pub fn handle_chat_stream_error(&mut self, error: String) {
        self.chat_state.waiting_for_response = false;
        self.chat_state.is_streaming = false;
        self.chat_state.streaming_response.clear();
        
        self.chat_state.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format!("Streaming Error: {}", error),
        });
        // Auto-scroll to the error message
        self.scroll_to_new_message(20); // Default viewport height
    }

    pub fn handle_logs_fetched(&mut self, logs: Vec<String>) {
        self.chat_state.logs_loading = false;
        self.chat_state.logs = logs;
        self.chat_state.logs_error = None;
        // Reset scroll position when new logs are loaded
        self.chat_state.logs_scroll_offset = 0;
        // Clear any existing search when new logs are loaded
        self.chat_state.logs_search_query.clear();
        self.chat_state.logs_search_matches.clear();
        self.chat_state.logs_current_match = None;
        self.chat_state.logs_search_mode = false;
    }

    pub fn handle_logs_error(&mut self, error: String) {
        self.chat_state.logs_loading = false;
        self.chat_state.logs_error = Some(error);
    }

    // Logs navigation methods
    pub fn logs_scroll_up(&mut self) {
        if self.chat_state.logs_scroll_offset > 0 {
            self.chat_state.logs_scroll_offset -= 1;
        }
    }

    pub fn logs_scroll_down(&mut self) {
        let max_scroll = self.chat_state.logs.len().saturating_sub(1);
        if self.chat_state.logs_scroll_offset < max_scroll {
            self.chat_state.logs_scroll_offset += 1;
        }
    }

    pub fn logs_scroll_top(&mut self) {
        self.chat_state.logs_scroll_offset = 0;
    }

    pub fn logs_scroll_bottom(&mut self) {
        self.chat_state.logs_scroll_offset = self.chat_state.logs.len().saturating_sub(1);
    }

    pub fn logs_start_search(&mut self) {
        self.chat_state.logs_search_mode = true;
        self.chat_state.logs_search_query.clear();
        self.chat_state.logs_search_matches.clear();
        self.chat_state.logs_current_match = None;
        // Switch to Insert mode for typing search query
        self.chat_state.input_mode = ChatInputMode::Insert;
    }

    pub fn logs_confirm_search(&mut self) {
        if !self.chat_state.logs_search_matches.is_empty() {
            self.chat_state.logs_current_match = Some(0);
            // Scroll to the first match when search is confirmed
            if let Some(&first_match) = self.chat_state.logs_search_matches.first() {
                self.chat_state.logs_scroll_offset = first_match.min(self.chat_state.logs.len().saturating_sub(1));
            }
        }
        // Exit search mode after confirming search so n/N keys work
        self.chat_state.logs_search_mode = false;
        // Return to Normal mode after confirming search
        self.chat_state.input_mode = ChatInputMode::Normal;
    }

    pub fn logs_exit_search(&mut self) {
        self.chat_state.logs_search_mode = false;
        self.chat_state.logs_search_query.clear();
        self.chat_state.logs_search_matches.clear();
        self.chat_state.logs_current_match = None;
        // Return to Normal mode after search
        self.chat_state.input_mode = ChatInputMode::Normal;
    }

    pub fn logs_add_to_search(&mut self, character: char) {
        self.chat_state.logs_search_query.push(character);
        self.update_logs_search();
    }

    pub fn logs_remove_from_search(&mut self) {
        self.chat_state.logs_search_query.pop();
        self.update_logs_search();
    }

    pub fn logs_next_match(&mut self) {
        if !self.chat_state.logs_search_matches.is_empty() {
            let current = self.chat_state.logs_current_match.unwrap_or(0);
            let next = (current + 1) % self.chat_state.logs_search_matches.len();
            self.chat_state.logs_current_match = Some(next);
            if let Some(&line_index) = self.chat_state.logs_search_matches.get(next) {
                self.chat_state.logs_scroll_offset = line_index.min(self.chat_state.logs.len().saturating_sub(1));
            }
        }
    }

    pub fn logs_prev_match(&mut self) {
        if !self.chat_state.logs_search_matches.is_empty() {
            let current = self.chat_state.logs_current_match.unwrap_or(0);
            let prev = if current == 0 {
                self.chat_state.logs_search_matches.len() - 1
            } else {
                current - 1
            };
            self.chat_state.logs_current_match = Some(prev);
            if let Some(&line_index) = self.chat_state.logs_search_matches.get(prev) {
                self.chat_state.logs_scroll_offset = line_index.min(self.chat_state.logs.len().saturating_sub(1));
            }
        }
    }

    fn update_logs_search(&mut self) {
        if self.chat_state.logs_search_query.is_empty() {
            self.chat_state.logs_search_matches.clear();
            self.chat_state.logs_current_match = None;
            return;
        }

        let query = self.chat_state.logs_search_query.to_lowercase();
        self.chat_state.logs_search_matches = self.chat_state.logs
            .iter()
            .enumerate()
            .filter(|(_, line)| line.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();

        // Don't set current_match or scroll until search is confirmed with Enter
        self.chat_state.logs_current_match = None;
    }

    // Pane navigation methods
    pub fn next_pane(&mut self) {
        self.chat_state.active_pane = match self.chat_state.active_pane {
            ChatPane::Input => ChatPane::Messages,
            ChatPane::Messages => {
                if self.chat_state.show_logs {
                    ChatPane::Logs
                } else {
                    ChatPane::Input
                }
            }
            ChatPane::Logs => ChatPane::Input,
        };
    }

    pub fn prev_pane(&mut self) {
        self.chat_state.active_pane = match self.chat_state.active_pane {
            ChatPane::Input => {
                if self.chat_state.show_logs {
                    ChatPane::Logs
                } else {
                    ChatPane::Messages
                }
            }
            ChatPane::Messages => ChatPane::Input,
            ChatPane::Logs => ChatPane::Messages,
        };
    }

    // Message scrolling methods
    pub fn messages_scroll_up(&mut self) {
        if self.chat_state.messages_scroll_offset > 0 {
            self.chat_state.messages_scroll_offset -= 1;
        }
    }

    pub fn messages_scroll_down(&mut self) {
        let total_lines = self.calculate_total_message_lines();
        if self.chat_state.messages_scroll_offset < total_lines.saturating_sub(1) {
            self.chat_state.messages_scroll_offset += 1;
        }
    }

    pub fn messages_scroll_top(&mut self) {
        self.chat_state.messages_scroll_offset = 0;
    }

    pub fn messages_scroll_bottom(&mut self) {
        let total_lines = self.calculate_total_message_lines();
        self.chat_state.messages_scroll_offset = total_lines.saturating_sub(1);
    }

    // Helper method to calculate total lines in all messages
    fn calculate_total_message_lines(&self) -> usize {
        if self.chat_state.messages.is_empty() {
            return 0;
        }

        self.chat_state.messages
            .iter()
            .map(|msg| {
                let role_prefix = match msg.role.as_str() {
                    "user" => "You: ",
                    "assistant" => "AI: ",
                    "system" => "System: ",
                    _ => "",
                };
                let full_text = format!("{}{}", role_prefix, msg.content);
                // Count lines in this message + 1 for empty line between messages
                full_text.lines().count() + 1
            })
            .sum()
    }

    // Auto-scroll to the newest message, centering it approximately
    fn scroll_to_new_message(&mut self, viewport_height: usize) {
        let total_lines = self.calculate_total_message_lines();
        if total_lines == 0 {
            return;
        }

        // Calculate the line number where the new message starts
        let mut current_line = 0;
        for msg in &self.chat_state.messages {
            let role_prefix = match msg.role.as_str() {
                "user" => "You: ",
                "assistant" => "AI: ",
                "system" => "System: ",
                _ => "",
            };
            let full_text = format!("{}{}", role_prefix, msg.content);
            let msg_lines = full_text.lines().count() + 1; // +1 for empty line between messages
            
            // If this is the last message (the one we just added), scroll to it
            if current_line + msg_lines >= total_lines {
                // Center the message approximately
                let center_offset = viewport_height / 2;
                self.chat_state.messages_scroll_offset = current_line.saturating_sub(center_offset);
                break;
            }
            
            current_line += msg_lines;
        }
    }

    // Model name input methods
    pub fn start_model_input(&mut self) {
        self.chat_state.model_input_mode = true;
        self.chat_state.model_input = self.chat_state.model_name.clone();
    }

    pub fn exit_model_input(&mut self) {
        self.chat_state.model_input_mode = false;
        self.chat_state.model_input.clear();
    }

    pub fn add_to_model_input(&mut self, character: char) {
        self.chat_state.model_input.push(character);
    }

    pub fn remove_from_model_input(&mut self) {
        self.chat_state.model_input.pop();
    }

    pub fn confirm_model_input(&mut self) {
        if !self.chat_state.model_input.trim().is_empty() {
            self.chat_state.model_name = self.chat_state.model_input.trim().to_string();
            // Save model name to file
            if let Err(e) = self.save_model_name() {
                eprintln!("Failed to save model name: {}", e);
            }
        }
        self.chat_state.model_input_mode = false;
        self.chat_state.model_input.clear();
    }

    /// Get the cross-platform data directory path
    fn get_data_dir() -> color_eyre::Result<std::path::PathBuf> {
        let home_dir = dirs::home_dir()
            .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine home directory"))?;
        
        let data_dir = home_dir.join(".datarobot").join("dr-llm-cli").join("data");
        Ok(data_dir)
    }

    /// Save model name to data directory
    fn save_model_name(&self) -> color_eyre::Result<()> {
        use std::fs;
        
        // Get the cross-platform data directory
        let data_dir = Self::get_data_dir()?;
        
        // Create data directory if it doesn't exist
        if !data_dir.exists() {
            fs::create_dir_all(&data_dir)
                .map_err(|e| color_eyre::eyre::eyre!("Failed to create data directory: {}", e))?;
        }

        let model_data = serde_json::json!({
            "model_name": self.chat_state.model_name
        });

        let json = serde_json::to_string_pretty(&model_data)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to serialize model name: {}", e))?;

        let config_file = data_dir.join("model_config.json");
        fs::write(config_file, json)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to write model config file: {}", e))?;

        Ok(())
    }

    /// Load model name from data directory
    fn load_model_name(&mut self) -> color_eyre::Result<()> {
        use std::fs;
        
        // Get the cross-platform data directory
        let data_dir = Self::get_data_dir()?;
        let config_file = data_dir.join("model_config.json");
        
        if !config_file.exists() {
            return Ok(()); // Use default model name
        }

        let json = fs::read_to_string(&config_file)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to read model config file: {}", e))?;

        let model_data: serde_json::Value = serde_json::from_str(&json)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to parse model config: {}", e))?;

        if let Some(model_name) = model_data.get("model_name").and_then(|v| v.as_str()) {
            self.chat_state.model_name = model_name.to_string();
        }

        Ok(())
    }

    /// Set a status message to display in the UI
    pub fn set_status_message(&mut self, message: String, message_type: StatusMessageType) {
        self.status_message = Some(message);
        self.status_message_type = message_type;
    }

    /// Clear the status message
    pub fn clear_status_message(&mut self) {
        self.status_message = None;
    }

    /// Toggle mark/unmark the currently selected deployment
    pub fn toggle_mark_deployment(&mut self) {
        if let Some(deployment) = self.get_selected_deployment() {
            if self.marked_deployments.contains(&deployment.id) {
                self.marked_deployments.remove(&deployment.id);
            } else {
                self.marked_deployments.insert(deployment.id);
            }
        }
    }

    /// Deactivate the currently selected deployment
    pub fn deactivate_deployment(&mut self) {
        if let Some(deployment) = self.get_selected_deployment() {
            let client = self.client.clone();
            let deployment_id = deployment.id.clone();
            let event_sender = self.events.get_sender();
            
            // Show loading message
            self.set_status_message(
                format!("Deactivating deployment: {}", deployment.label),
                StatusMessageType::Info
            );
            
            tokio::spawn(async move {
                match client.change_deployment_status(&deployment_id, "inactive").await {
                    Ok(_) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::DeploymentOperationSuccess { 
                                message: format!("Successfully deactivated deployment: {}", deployment_id)
                            }
                        ));
                        // Refresh deployments after successful deactivation
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::RefreshDeployments
                        ));
                    }
                    Err(e) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::DeploymentOperationError { 
                                message: format!("Failed to deactivate deployment {}: {}", deployment_id, e)
                            }
                        ));
                    }
                }
            });
        }
    }

    /// Delete the currently selected deployment
    pub fn delete_deployment(&mut self) {
        if let Some(deployment) = self.get_selected_deployment() {
            let client = self.client.clone();
            let deployment_id = deployment.id.clone();
            let event_sender = self.events.get_sender();
            
            // Remove from marked deployments if it was marked
            self.marked_deployments.remove(&deployment_id);
            
            // Show loading message
            self.set_status_message(
                format!("Deleting deployment: {}", deployment.label),
                StatusMessageType::Info
            );
            
            tokio::spawn(async move {
                match client.delete_deployment(&deployment_id).await {
                    Ok(_) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::DeploymentOperationSuccess { 
                                message: format!("Successfully deleted deployment: {}", deployment_id)
                            }
                        ));
                        // Send event to remove from local state instead of refreshing
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::RemoveDeployment { deployment_id }
                        ));
                    }
                    Err(e) => {
                        let _ = event_sender.send(crate::event::Event::App(
                            AppEvent::DeploymentOperationError { 
                                message: format!("Failed to delete deployment {}: {}", deployment_id, e)
                            }
                        ));
                    }
                }
            });
        }
    }

    /// Bulk deactivate all marked deployments
    pub fn bulk_deactivate_marked(&mut self) {
        if self.marked_deployments.is_empty() {
            self.set_status_message(
                "No deployments marked for deactivation".to_string(),
                StatusMessageType::Error
            );
            return;
        }

        let client = self.client.clone();
        let marked_ids: Vec<String> = self.marked_deployments.iter().cloned().collect();
        let event_sender = self.events.get_sender();
        
        // Show loading message
        self.set_status_message(
            format!("Bulk deactivating {} deployments...", marked_ids.len()),
            StatusMessageType::Info
        );
        
        // Clear marked deployments immediately for better UX
        self.marked_deployments.clear();
        
        tokio::spawn(async move {
            let mut success_count = 0;
            let mut error_count = 0;
            
            for deployment_id in marked_ids {
                match client.change_deployment_status(&deployment_id, "inactive").await {
                    Ok(_) => {
                        success_count += 1;
                    }
                    Err(_e) => {
                        error_count += 1;
                    }
                }
            }
            
            let message = format!("Bulk deactivation completed: {} successful, {} failed", success_count, error_count);
            
            let _ = event_sender.send(crate::event::Event::App(
                AppEvent::DeploymentOperationSuccess { message }
            ));
            
            // Refresh deployments after bulk operation
            let _ = event_sender.send(crate::event::Event::App(
                AppEvent::RefreshDeployments
            ));
        });
    }

    /// Bulk delete all marked deployments
    pub fn bulk_delete_marked(&mut self) {
        if self.marked_deployments.is_empty() {
            self.set_status_message(
                "No deployments marked for deletion".to_string(),
                StatusMessageType::Error
            );
            return;
        }

        let client = self.client.clone();
        let marked_ids: Vec<String> = self.marked_deployments.iter().cloned().collect();
        let event_sender = self.events.get_sender();
        
        // Show loading message
        self.set_status_message(
            format!("Bulk deleting {} deployments...", marked_ids.len()),
            StatusMessageType::Info
        );
        
        // Clear marked deployments immediately for better UX
        self.marked_deployments.clear();
        
        tokio::spawn(async move {
            let mut success_count = 0;
            let mut error_count = 0;
            let mut successful_deletions = Vec::new();
            
            for deployment_id in marked_ids {
                match client.delete_deployment(&deployment_id).await {
                    Ok(_) => {
                        success_count += 1;
                        successful_deletions.push(deployment_id);
                    }
                    Err(_e) => {
                        error_count += 1;
                    }
                }
            }
            
            let message = format!("Bulk deletion completed: {} successful, {} failed", success_count, error_count);
            
            let _ = event_sender.send(crate::event::Event::App(
                AppEvent::DeploymentOperationSuccess { message }
            ));
            
            // Send event to remove successful deletions from local state
            for deployment_id in successful_deletions {
                let _ = event_sender.send(crate::event::Event::App(
                    AppEvent::RemoveDeployment { deployment_id }
                ));
            }
        });
    }

    /// Remove deployment from local state and update JSON file
    pub fn remove_deployment_from_state(&mut self, deployment_id: &str) {
        // Remove from main deployments list
        self.deployments.retain(|d| d.id != deployment_id);
        
        // Remove from LLM deployments list
        self.llm_deployments.retain(|d| d.id != deployment_id);
        
        // Remove from filtered deployments if it exists there
        self.filtered_deployments.retain(|d| d.id != deployment_id);
        
        // Remove from marked deployments
        self.marked_deployments.remove(deployment_id);
        
        // Update selection index if needed
        let active_deployments = self.get_active_deployments();
        if self.selected_deployment_index >= active_deployments.len() && !active_deployments.is_empty() {
            self.selected_deployment_index = active_deployments.len() - 1;
        } else if active_deployments.is_empty() {
            self.selected_deployment_index = 0;
        }
        
        // Update the local JSON file
        if let Err(e) = crate::client::DataRobotClient::save_deployments_to_file(&self.deployments) {
            self.set_status_message(
                format!("Failed to update local deployments file: {}", e),
                StatusMessageType::Error
            );
        }
    }

}
