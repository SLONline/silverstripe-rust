//! SilverStripe\Dev\Command\GenerateSecureToken – `sake generatesecuretoken`

use super::dev_command::{DevCommand, Input, FAILURE, SUCCESS};
use crate::cli::console::{InputOption, OptionMode};
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

/// `GenerateSecureToken`: the `generatesecuretoken` command (`dev/generatesecuretoken`)
pub struct GenerateSecureToken;

/// RandomGenerator::randomToken($algorithm) = hash($algorithm, random_bytes(64)); the algorithms
/// of hash_algos() this port has
pub fn random_token(algorithm: &str) -> Option<String> {
    let rnd = crate::control::session::random_hex(64);
    let bytes: Vec<u8> = (0..rnd.len()).step_by(2).map(|i| u8::from_str_radix(&rnd[i..i + 2], 16).unwrap_or(0)).collect();
    let hex = |d: &[u8]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    match algorithm {
        "sha1" => {
            use sha1::{Digest, Sha1};
            Some(hex(&Sha1::digest(&bytes)))
        }
        "md5" => {
            use md5::{Digest, Md5};
            Some(hex(&Md5::digest(&bytes)))
        }
        _ => None,
    }
}

impl PolyCommand for GenerateSecureToken {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN"]
    }

    fn get_name(&self) -> String {
        "generatesecuretoken".into()
    }

    fn get_description(&self) -> String {
        "Generate a secure token".into()
    }

    fn get_title(&self) -> String {
        "Secure token".into()
    }

    fn get_options(&self) -> Vec<InputOption> {
        vec![InputOption::new(
            "algorithm",
            None,
            OptionMode::Required,
            "The hashing algorithm used to generate the token. Can be any identifier listed in <href=https://www.php.net/manual/en/function.hash-algos.php>hash_algos()</>",
        )
        .with_default("sha1")]
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.dev_command_run(ds, input, output)
    }
}

impl DevCommand for GenerateSecureToken {
    fn get_heading(&self, _ds: &DataStore) -> String {
        "Generating new token".into()
    }

    fn execute(&self, _ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        let algorithm = input.get_option_value("algorithm").unwrap_or_else(|| "sha1".into());
        let Some(token) = random_token(&algorithm) else {
            // hash() throws a ValueError
            eprintln!("hash(): Argument #1 ($algo) must be a valid hashing algorithm");
            return FAILURE;
        };
        output.write_for_html(&["<code>"], false);
        output.writeln(&[&token]);
        output.write_for_html(&["</code>"], false);
        SUCCESS
    }
}
