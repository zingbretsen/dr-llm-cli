use color_eyre::eyre::OptionExt;
use futures::{FutureExt, StreamExt};
use ratatui::crossterm::event::Event as CrosstermEvent;
use std::time::Duration;
use tokio::sync::mpsc;

/// The frequency at which tick events are emitted.
const TICK_FPS: f64 = 30.0;

/// Representation of all possible events.
#[derive(Clone, Debug)]
pub enum Event {
    /// An event that is emitted on a regular schedule.
    ///
    /// Use this event to run any code which has to run outside of being a direct response to a user
    /// event. e.g. polling exernal systems, updating animations, or rendering the UI based on a
    /// fixed frame rate.
    Tick,
    /// Crossterm events.
    ///
    /// These events are emitted by the terminal.
    Crossterm(CrosstermEvent),
    /// Application events.
    ///
    /// Use this event to emit custom events that are specific to your application.
    App(AppEvent),
}

/// Application events.
///
/// You can extend this enum with your own custom events.
#[derive(Clone, Debug)]
pub enum AppEvent {
    /// Quit the application.
    Quit,
    /// Navigate up in deployment list.
    NavigateUp,
    /// Navigate down in deployment list.
    NavigateDown,
    /// Jump to top of deployment list.
    NavigateTop,
    /// Jump to bottom of deployment list.
    NavigateBottom,
    /// Page up in deployment list.
    PageUp,
    /// Page down in deployment list.
    PageDown,
    /// Toggle status filter (active/inactive/all).
    ToggleStatusFilter,
    /// Toggle target type filter.
    ToggleTargetTypeFilter,
    /// Toggle sharing filter.
    ToggleSharingFilter,
    /// Toggle sort mode.
    ToggleSortMode,
    /// Open deployment in browser.
    OpenDeployment,
    /// Refresh deployments manually.
    RefreshDeployments,
    /// Start search mode.
    StartSearch,
    /// Exit search mode and keep filtered results.
    ExitSearchKeepFilter,
    /// Exit search mode and revert to all deployments.
    ExitSearchRevertFilter,
    /// Add character to search query.
    SearchInput { character: char },
    /// Backspace in search query.
    SearchBackspace,
    /// Update deployment fetching progress (pages).
    DeploymentFetchProgress { pages_fetched: usize, total_pages: Option<usize> },
    /// Deployment fetching completed.
    DeploymentFetchComplete { deployments: Vec<crate::client::Deployment> },
    /// Deployment fetching failed.
    DeploymentFetchError { error: String },
    /// Enter chat mode with selected deployment.
    EnterChat,
    /// Exit chat mode back to browsing.
    ExitChat,
    /// Send chat message.
    SendMessage,
    /// Add character to chat input.
    ChatInput { character: char },
    /// Backspace in chat input.
    ChatBackspace,
    /// Enter normal mode in chat.
    EnterNormalMode,
    /// Enter insert mode in chat.
    EnterInsertMode,
    /// Toggle help display in chat.
    ToggleHelp,
    /// Toggle logs panel in chat.
    ToggleLogs,
    /// Logs fetched successfully.
    LogsFetched { logs: Vec<String> },
    /// Logs fetch error occurred.
    LogsError { error: String },
    /// Logs navigation events
    LogsScrollUp,
    LogsScrollDown,
    LogsScrollTop,
    LogsScrollBottom,
    LogsStartSearch,
    LogsConfirmSearch,
    LogsExitSearch,
    LogsSearchInput { character: char },
    LogsSearchBackspace,
    LogsNextMatch,
    LogsPrevMatch,
    /// Pane navigation events
    NextPane,
    PrevPane,
    /// Message scrolling events
    MessagesScrollUp,
    MessagesScrollDown,
    MessagesScrollTop,
    MessagesScrollBottom,
    /// Chat response received from deployment.
    ChatResponse { response: String },
    /// Chat error occurred.
    ChatError { error: String },
    /// Chat streaming chunk received.
    ChatStreamChunk { content: String },
    /// Chat streaming completed.
    ChatStreamComplete,
    /// Chat streaming error occurred.
    ChatStreamError { error: String },
    /// Model name input events
    StartModelInput,
    ExitModelInput,
    ModelInput { character: char },
    ModelInputBackspace,
    ModelInputConfirm,
    /// Mark/unmark current deployment
    ToggleMarkDeployment,
    /// Deactivate current deployment
    DeactivateDeployment,
    /// Delete current deployment
    DeleteDeployment,
    /// Bulk deactivate marked deployments
    BulkDeactivateMarked,
    /// Bulk delete marked deployments
    BulkDeleteMarked,
    /// Remove deployment from local state
    RemoveDeployment { deployment_id: String },
    /// Deployment operation succeeded
    DeploymentOperationSuccess { message: String },
    /// Deployment operation failed
    DeploymentOperationError { message: String },
}

/// Terminal event handler.
#[derive(Debug)]
pub struct EventHandler {
    /// Event sender channel.
    sender: mpsc::UnboundedSender<Event>,
    /// Event receiver channel.
    receiver: mpsc::UnboundedReceiver<Event>,
}

impl EventHandler {
    /// Constructs a new instance of [`EventHandler`] and spawns a new thread to handle events.
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        let actor = EventTask::new(sender.clone());
        tokio::spawn(async { actor.run().await });
        Self { sender, receiver }
    }

    /// Receives an event from the sender.
    ///
    /// This function blocks until an event is received.
    ///
    /// # Errors
    ///
    /// This function returns an error if the sender channel is disconnected. This can happen if an
    /// error occurs in the event thread. In practice, this should not happen unless there is a
    /// problem with the underlying terminal.
    pub async fn next(&mut self) -> color_eyre::Result<Event> {
        self.receiver
            .recv()
            .await
            .ok_or_eyre("Failed to receive event")
    }

    /// Queue an app event to be sent to the event receiver.
    ///
    /// This is useful for sending events to the event handler which will be processed by the next
    /// iteration of the application's event loop.
    pub fn send(&mut self, app_event: AppEvent) {
        // Ignore the result as the reciever cannot be dropped while this struct still has a
        // reference to it
        let _ = self.sender.send(Event::App(app_event));
    }

    /// Get a clone of the event sender for background tasks.
    pub fn get_sender(&self) -> mpsc::UnboundedSender<Event> {
        self.sender.clone()
    }
}

/// A thread that handles reading crossterm events and emitting tick events on a regular schedule.
struct EventTask {
    /// Event sender channel.
    sender: mpsc::UnboundedSender<Event>,
}

impl EventTask {
    /// Constructs a new instance of [`EventThread`].
    fn new(sender: mpsc::UnboundedSender<Event>) -> Self {
        Self { sender }
    }

    /// Runs the event thread.
    ///
    /// This function emits tick events at a fixed rate and polls for crossterm events in between.
    async fn run(self) -> color_eyre::Result<()> {
        let tick_rate = Duration::from_secs_f64(1.0 / TICK_FPS);
        let mut reader = crossterm::event::EventStream::new();
        let mut tick = tokio::time::interval(tick_rate);
        loop {
            let tick_delay = tick.tick();
            let crossterm_event = reader.next().fuse();
            tokio::select! {
              _ = self.sender.closed() => {
                break;
              }
              _ = tick_delay => {
                self.send(Event::Tick);
              }
              Some(Ok(evt)) = crossterm_event => {
                self.send(Event::Crossterm(evt));
              }
            };
        }
        Ok(())
    }

    /// Sends an event to the receiver.
    fn send(&self, event: Event) {
        // Ignores the result because shutting down the app drops the receiver, which causes the send
        // operation to fail. This is expected behavior and should not panic.
        let _ = self.sender.send(event);
    }
}
