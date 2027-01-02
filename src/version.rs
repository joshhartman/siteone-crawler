// SiteOne Crawler - Version
// (c) Jan Reges <jan.reges@siteone.cz>

pub const CODE: &str = "2.7.0.20260925-dev";

/// Chrome major version of the default desktop User-Agent (`Chrome/<major>.0.0.0`). Set it to the
/// current stable Chrome with every release.
pub const CHROME_MAJOR: u32 = 159;

/// The crawler's name: added as ` (SiteOne)` to the end of the User-Agent (also by the GUI's external
/// link check), sent alone with the robots.txt requests, obeyed in robots.txt groups and named in the
/// `X-Crawler-Info` header. Cloudflare challenges a User-Agent that contains `SiteOne-Crawler`.
pub const USER_AGENT_SIGNATURE: &str = "SiteOne";
