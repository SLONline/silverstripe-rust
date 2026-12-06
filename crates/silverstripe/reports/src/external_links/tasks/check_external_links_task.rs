//! `SilverStripe\Reports\ExternalLinks\Tasks\CheckExternalLinksTask` – records the broken external links of
//! the pages (BrokenExternalPageTrackStatus / BrokenExternalPageTrack / BrokenExternalLink) and marks them
//! with the `ss-broken` class in the page content

use std::sync::OnceLock;

use html5::dom::{Dom, NodeId, DOCUMENT};
use regex::Regex;

use super::curl_link_checker::CurlLinkChecker;
use super::link_checker::LinkChecker;
use crate::external_links::model::broken_external_link;
use crate::external_links::model::broken_external_page_track::BrokenExternalPageTrack;
use crate::external_links::model::broken_external_page_track_status::BrokenExternalPageTrackStatus;
use framework::cli::console::Input;
use framework::orm::data_object::{DataObject, OrmError};
use framework::php_serialize::PhpValue;
use framework::view::parsers::html_value::HtmlValue;
use framework::dev::build_task::BuildTask;
use framework::dev::command::dev_command::{FAILURE, SUCCESS};
use framework::orm::DataStore;
use framework::poly_execution::poly_command::PolyCommand;
use framework::poly_execution::poly_output::PolyOutput;

/// `CheckExternalLinksTask`: the BuildTask that checks the external links of the published pages.
pub struct CheckExternalLinksTask;

impl PolyCommand for CheckExternalLinksTask {
    /// `permissions_for_browser_execution` config (merged with the parent classes', `false` entries dropped)
    fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
        vec!["ADMIN", "ALL_DEV_ADMIN", "BUILDTASK_CAN_RUN"]
    }

    fn get_name(&self) -> String {
        framework::dev::build_task::task_name(self)
    }

    fn get_description(&self) -> String {
        "A task that records external broken links in the SiteTree".into()
    }

    fn get_title(&self) -> String {
        self.title().into()
    }

    fn run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        self.build_task_run(ds, input, output)
    }
}

impl BuildTask for CheckExternalLinksTask {
    fn class_name(&self) -> &'static str {
        "SilverStripe\\Reports\\ExternalLinks\\Tasks\\CheckExternalLinksTask"
    }

    fn command_name(&self) -> &'static str {
        "CheckExternalLinksTask"
    }

    fn title(&self) -> &'static str {
        "Checking broken External links in the SiteTree"
    }

    fn execute(&self, ds: &DataStore, _input: &Input, output: &mut PolyOutput) -> i32 {
        let checker = CurlLinkChecker::default();
        match self.run_links_check(ds, &checker, output, None) {
            Ok(_) => SUCCESS,
            Err(e) => {
                // an uncaught exception
                output.writeln(&[&format!("<error>{e}</>")]);
                FAILURE
            }
        }
    }
}

/// `ignore_codes` config: HTTP codes that are not treated as broken
const IGNORE_CODES: &[i64] = &[];

fn ss_broken() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\b(ss-broken)\b").unwrap())
}

impl CheckExternalLinksTask {
    /// checkPageLink(): records the link when it is broken and updates its `ss-broken` class
    fn check_page_link(&self, ds: &DataStore, checker: &dyn LinkChecker, page_track: &DataObject, dom: &mut Dom, link: NodeId) -> Result<(), OrmError> {
        let mut class = dom.attr(link, "class").unwrap_or("").to_string();
        let href = dom.attr(link, "href").unwrap_or("").to_string();
        let marked_broken = ss_broken().is_match(&class);

        // Check link
        let Some(http_code) = checker.check_link(&href) else {
            // Null link means uncheckable, such as an internal link
            return Ok(());
        };

        // If this code is broken then mark as such
        let found_broken = Self::is_code_broken(Some(http_code));
        if found_broken {
            let mut broken_link = DataObject::create(ds, broken_external_link::CLASS);
            broken_link.set_field("Link", PhpValue::Str(href.clone()));
            broken_link.set_field("HTTPCode", PhpValue::Int(http_code));
            broken_link.set_field("TrackID", PhpValue::Int(page_track.id()));
            // Slight denormalisation here for performance reasons
            broken_link.set_field("StatusID", page_track.get_field("StatusID"));
            broken_link.write(ds)?;
        }

        // Check if we need to update CSS class, otherwise return
        if marked_broken == found_broken {
            return Ok(());
        }
        if found_broken {
            class.push_str(" ss-broken");
        } else {
            static REMOVE: OnceLock<Regex> = OnceLock::new();
            class = REMOVE.get_or_init(|| Regex::new(r"\s*\b(ss-broken)\b\s*").unwrap()).replace_all(&class, " ").into_owned();
        }
        dom.set_attr(link, "class", class.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']));
        Ok(())
    }

    /// isCodeBroken()
    fn is_code_broken(http_code: Option<i64>) -> bool {
        // Null represents no request attempted
        let Some(code) = http_code else { return false };
        // do we have any whitelisted codes
        if IGNORE_CODES.contains(&code) {
            return false;
        }
        // Check if code is outside valid range
        !(200..=302).contains(&code)
    }

    /// runLinksCheck(): checks the pages of the running status (at most `limit`); returns the status
    pub fn run_links_check(&self, ds: &DataStore, checker: &dyn LinkChecker, output: &mut PolyOutput, limit: Option<usize>) -> Result<DataObject, OrmError> {
        // Check the current status
        let mut status = BrokenExternalPageTrackStatus::get_or_create(ds)?;

        // Calculate pages to run
        let mut page_tracks = BrokenExternalPageTrackStatus::get_incomplete_tracks(&status);
        if let Some(l) = limit.filter(|l| *l > 0) {
            page_tracks = page_tracks.limit(l);
        }

        // Check each page
        for mut page_track in page_tracks.to_vec(ds)? {
            // Flag as complete
            page_track.set_field("Processed", PhpValue::Int(1));
            page_track.write(ds)?;

            // Check value of html area
            let Some(mut page) = BrokenExternalPageTrack::page(ds, &page_track)? else {
                output.writeln(&[&format!("Unable to find page with ID {}. Continuing.", page_track.get_field("PageID").to_php_string())]);
                continue;
            };

            // `$page->Title`, `$page->Content`: getField() (a virtual page reads its source page)
            let title = page.get_field_in(ds, "Title")?.to_php_string();
            output.writeln(&[&format!("Checking {title}")]);
            let mut html_value = HtmlValue::new(&page.get_field_in(ds, "Content")?.to_php_string());

            // Check each link
            let links: Vec<NodeId> = html_value.dom.descendants(DOCUMENT).into_iter().filter(|&n| html_value.dom.tag_name(n) == Some("a")).collect();
            for link in links {
                self.check_page_link(ds, checker, &page_track, &mut html_value.dom, link)?;
            }

            // Update content of page based on link fixes / breakages
            page.set_field("Content", PhpValue::Str(html_value.get_content()));
            if let Err(ex) = page.write(ds) {
                if ex.result.is_none() {
                    return Err(ex);
                }
                // ValidationException
                output.writeln(&[&format!("Exception caught for {title}, skipping. Message: {}", ex.message)]);
                continue;
            }

            // Once all links have been created for this page update HasBrokenLinks
            let count = BrokenExternalPageTrack::broken_links(&page_track).count(ds)?;
            output.writeln(&[&format!("Found {count} broken links")]);
            if count != 0 {
                // Bypass the ORM as syncLinkTracking does not allow you to update HasBrokenLink to true
                // (the track's ID, as in PHP)
                ds.exec(format!("UPDATE \"SiteTree\" SET \"HasBrokenLink\" = 1 WHERE \"ID\" = '{}'", page_track.id()));
            }
        }

        BrokenExternalPageTrackStatus::update_job_info(ds, &mut status, "Updating completed pages")?;
        BrokenExternalPageTrackStatus::update_status(ds, &mut status)?;
        Ok(status)
    }
}
