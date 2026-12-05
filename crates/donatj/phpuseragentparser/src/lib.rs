//! donatj/phpuseragentparser: parses a User-Agent header into platform, browser and browser version

pub mod user_agent;
pub mod user_agent_parser;

pub use user_agent::UserAgent;
pub use user_agent_parser::{parse_user_agent, UserAgentParser};
