use crate::app::App;
use crate::config::DataRobotConfig;

pub mod app;
pub mod client;
pub mod config;
pub mod event;
pub mod ui;

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;
    
    let config = DataRobotConfig::from_env()?;
    let terminal = ratatui::init();
    let result = App::new(config).run(terminal).await;
    ratatui::restore();
    result
}
