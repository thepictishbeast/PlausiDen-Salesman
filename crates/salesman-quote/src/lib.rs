//! Engagement scoping, effort estimation and Statement-of-Work generation for
//! PlausiDen's security services.
//!
//! Quoting is the step where a mis-set number costs real money in both
//! directions — under-scope and the engagement runs at a loss, over-scope and
//! the bid is lost — so the model here is deliberately explicit: every figure
//! traces to a documented unit of effort, and the tests pin the arithmetic
//! rather than describing it.
//!
//! # Model
//!
//! Effort is estimated in engineer-days, then priced at a blended day rate.
//! Volume scaling is sub-linear for bulk hosts (the tenth similar host costs
//! far less to assess than the first), and a complexity multiplier covers
//! stacks that are genuinely slower to test.
//!
//! # A note on what a quote is
//!
//! A quote is a commercial offer, not an invoice: it states scope, effort and
//! price so both sides can agree what "done" means before work starts.

use std::fmt::Write as _;

/// Blended day rate for assessment work, in whole USD (8-hour engineer-day).
pub const DAILY_RATE: u32 = 1_600;
/// Flat fee covering scoping, threat modelling, report synthesis and readout.
pub const SETUP_REPORTING_FEE: u32 = 1_200;
/// Surcharge for rush turnaround or out-of-hours testing, in percent.
pub const EXPEDITED_SURCHARGE_PCT: u32 = 25;
/// Flat add-on to extend the remediation retest window to 60 days.
pub const EXTENDED_RETEST_FEE: u32 = 1_000;

/// How much slower a stack is to assess than a conventional one.
///
/// Expressed in percent (100 = no change) so all arithmetic stays in integers:
/// money is never computed in floating point here, because repeated `f64`
/// rounding is exactly how a quote total ends up a cent away from its own line
/// items on a signed document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Complexity {
    /// Conventional REST/MVC application or a flat network.
    Standard,
    /// Some awkwardness: SSO federation, a message bus, mixed hosting.
    Moderate,
    /// GraphQL, WebSockets, payment flows, multi-tenant authorization matrices.
    High,
}

impl Complexity {
    /// Multiplier in percent.
    #[must_use]
    pub const fn pct(self) -> u32 {
        match self {
            Complexity::Standard => 100,
            Complexity::Moderate => 115,
            Complexity::High => 125,
        }
    }

    /// Parse from a CLI-style string. Unknown values are rejected rather than
    /// silently treated as Standard — quietly quoting the cheapest tier for a
    /// typo is a commercial bug, not a convenience.
    pub fn parse(s: &str) -> Result<Self, QuoteError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "standard" => Ok(Complexity::Standard),
            "moderate" => Ok(Complexity::Moderate),
            "high" => Ok(Complexity::High),
            other => Err(QuoteError::UnknownComplexity(other.to_string())),
        }
    }
}

/// Depth of an adversary-simulation campaign, which sets the weekly rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Campaign {
    /// Starts from a foothold the client grants; no initial-access phase.
    AssumeBreach,
    /// Includes earning initial access from outside.
    ExternalEntry,
    /// Adds sustained work against mature endpoint detection.
    DetectionResistant,
}

impl Campaign {
    /// Weekly price in whole USD.
    #[must_use]
    pub const fn weekly_rate(self) -> u32 {
        match self {
            Campaign::AssumeBreach => 8_500,
            Campaign::ExternalEntry => 9_500,
            Campaign::DetectionResistant => 10_500,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Campaign::AssumeBreach => "Assumed-breach scenario",
            Campaign::ExternalEntry => "External entry + internal escalation",
            Campaign::DetectionResistant => "Detection-resistant, full campaign",
        }
    }

    pub fn parse(s: &str) -> Result<Self, QuoteError> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "assume_breach" => Ok(Campaign::AssumeBreach),
            "external_entry" => Ok(Campaign::ExternalEntry),
            "detection_resistant" => Ok(Campaign::DetectionResistant),
            other => Err(QuoteError::UnknownCampaign(other.to_string())),
        }
    }
}

/// Why a quote could not be produced.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuoteError {
    /// The scope described no work, so any price would be invented.
    #[error("scope is empty — nothing to assess, so there is nothing to price")]
    EmptyScope,
    /// Campaign length outside what a single engagement sensibly covers.
    #[error("campaign length {0} weeks is outside the supported 1–8")]
    CampaignWeeks(u32),
    /// Complexity string did not match a known tier.
    #[error("unknown complexity '{0}' (standard|moderate|high)")]
    UnknownComplexity(String),
    /// Campaign string did not match a known depth.
    #[error("unknown campaign '{0}' (assume_breach|external_entry|detection_resistant)")]
    UnknownCampaign(String),
    /// A client name is required — an unnamed SOW cannot be signed.
    #[error("client name is required")]
    MissingClient,
}

/// One priced row on the quote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineItem {
    pub description: String,
    /// Effort in half-days (so 3 == 1.5 days) — integers keep the totals exact.
    pub half_days: u32,
    /// Price in whole USD. Zero means genuinely included, not free-of-charge
    /// work hidden inside another line.
    pub price_usd: u32,
}

impl LineItem {
    /// Effort rendered for a human, e.g. "1.5 days".
    #[must_use]
    pub fn effort_label(&self) -> String {
        if self.half_days == 0 {
            "—".to_string()
        } else if self.half_days.is_multiple_of(2) {
            format!("{} days", self.half_days / 2)
        } else {
            format!("{}.5 days", self.half_days / 2)
        }
    }
}

/// A complete, priced engagement offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    pub client: String,
    pub tier: String,
    pub scope: String,
    pub items: Vec<LineItem>,
    pub expedited: bool,
    pub extended_retest: bool,
}

impl Quote {
    /// Total effort in half-days across every line.
    #[must_use]
    pub fn total_half_days(&self) -> u32 {
        self.items.iter().map(|i| i.half_days).sum()
    }

    /// Effort rendered for a human.
    #[must_use]
    pub fn total_effort_label(&self) -> String {
        let hd = self.total_half_days();
        if hd.is_multiple_of(2) {
            format!("{} days", hd / 2)
        } else {
            format!("{}.5 days", hd / 2)
        }
    }

    /// Price before surcharges.
    #[must_use]
    pub fn subtotal_usd(&self) -> u32 {
        self.items.iter().map(|i| i.price_usd).sum()
    }

    /// The rush surcharge, if any. Applied to the assessment subtotal only.
    #[must_use]
    pub fn surcharge_usd(&self) -> u32 {
        if self.expedited {
            // Integer maths, rounded to the nearest dollar rather than
            // truncated, so the total always equals the printed line items.
            let base = self.subtotal_usd() - self.extended_retest_fee();
            (base * EXPEDITED_SURCHARGE_PCT).div_ceil(100)
        } else {
            0
        }
    }

    fn extended_retest_fee(&self) -> u32 {
        if self.extended_retest {
            EXTENDED_RETEST_FEE
        } else {
            0
        }
    }

    /// What the client pays.
    #[must_use]
    pub fn total_usd(&self) -> u32 {
        self.subtotal_usd() + self.surcharge_usd()
    }
}

/// Round a half-day count up to a whole half-day, with a floor.
const fn round_half_days(tenths_of_day: u32, min_half_days: u32) -> u32 {
    // tenths -> half-days, rounding up so we never under-quote our own time.
    let hd = tenths_of_day.div_ceil(5);
    if hd < min_half_days {
        min_half_days
    } else {
        hd
    }
}

/// Quote a web application / API assessment.
///
/// Effort comes from a fixed scaffold (authentication, session handling, the
/// general shape of the app), the count of distinct interactive endpoints, and
/// an allowance per additional role — testing whether role A can reach role B's
/// data is a matrix, so each extra role adds real work.
pub fn quote_web(
    client: &str,
    target: &str,
    endpoints: u32,
    roles: u32,
    complexity: Complexity,
    expedited: bool,
    extended_retest: bool,
) -> Result<Quote, QuoteError> {
    if client.trim().is_empty() {
        return Err(QuoteError::MissingClient);
    }
    if endpoints == 0 {
        return Err(QuoteError::EmptyScope);
    }
    let roles = roles.max(1);

    // Tenths of a day: scaffold 1.5d, 0.15d per endpoint, 0.5d per extra role.
    let tenths = 15 + endpoints * 15 / 10 + (roles - 1) * 5;
    let scaled = tenths * complexity.pct() / 100;
    let half_days = round_half_days(scaled, 3);

    let items = vec![
        LineItem {
            description: "Scoping, threat modelling, reporting and readout".into(),
            half_days: 2,
            price_usd: SETUP_REPORTING_FEE,
        },
        LineItem {
            description: format!(
                "Web/API assessment — {endpoints} endpoints, {roles} role(s), {} complexity",
                match complexity {
                    Complexity::Standard => "standard",
                    Complexity::Moderate => "moderate",
                    Complexity::High => "high",
                }
            ),
            half_days,
            price_usd: half_days * DAILY_RATE / 2,
        },
        retest_line(extended_retest),
    ];

    Ok(Quote {
        client: client.trim().to_string(),
        tier: "Application & API Security Assessment".into(),
        scope: format!("{target} — {endpoints} interactive endpoints, {roles} role(s)"),
        items: with_optional_retest(items, extended_retest),
        expedited,
        extended_retest,
    })
}

/// Quote an infrastructure / network assessment.
///
/// External addresses cost more each than internal hosts (every exposed service
/// is verified by hand), and bulk ranges scale sub-linearly. A directory domain
/// is priced as its own block of work because mapping trust and privilege
/// relationships does not shrink with host count.
pub fn quote_infra(
    client: &str,
    external_ips: u32,
    internal_hosts: u32,
    directory_domains: u32,
    complexity: Complexity,
    expedited: bool,
    extended_retest: bool,
) -> Result<Quote, QuoteError> {
    if client.trim().is_empty() {
        return Err(QuoteError::MissingClient);
    }
    if external_ips == 0 && internal_hosts == 0 && directory_domains == 0 {
        return Err(QuoteError::EmptyScope);
    }

    // Tenths of a day. Bulk discount past the first 16 external / 32 internal.
    let ext = if external_ips <= 16 {
        external_ips * 25 / 10
    } else {
        16 * 25 / 10 + (external_ips - 16) * 125 / 100
    };
    let int = if internal_hosts <= 32 {
        internal_hosts * 15 / 10
    } else {
        32 * 15 / 10 + (internal_hosts - 32) * 75 / 100
    };
    let dir = directory_domains * 15;

    let scaled = (ext + int + dir) * complexity.pct() / 100;
    let half_days = round_half_days(scaled, 3);

    let scope = format!(
        "{external_ips} external address(es), {internal_hosts} internal host(s), \
         {directory_domains} directory domain(s)"
    );

    let items = vec![
        LineItem {
            description: "Scoping, rules of engagement, reporting and readout".into(),
            half_days: 2,
            price_usd: SETUP_REPORTING_FEE,
        },
        LineItem {
            description: format!("Infrastructure assessment — {scope}"),
            half_days,
            price_usd: half_days * DAILY_RATE / 2,
        },
        retest_line(extended_retest),
    ];

    Ok(Quote {
        client: client.trim().to_string(),
        tier: "Infrastructure & Network Penetration Test".into(),
        scope,
        items: with_optional_retest(items, extended_retest),
        expedited,
        extended_retest,
    })
}

/// Quote an adversary-simulation campaign, sold by the week against agreed
/// objectives rather than by host count.
pub fn quote_campaign(
    client: &str,
    weeks: u32,
    campaign: Campaign,
    expedited: bool,
    extended_retest: bool,
) -> Result<Quote, QuoteError> {
    if client.trim().is_empty() {
        return Err(QuoteError::MissingClient);
    }
    if weeks == 0 || weeks > 8 {
        return Err(QuoteError::CampaignWeeks(weeks));
    }

    let items = vec![
        LineItem {
            description: format!(
                "Adversary simulation — {weeks} week(s), {}",
                campaign.label()
            ),
            half_days: weeks * 10, // 5 working days per week
            price_usd: campaign.weekly_rate() * weeks,
        },
        LineItem {
            description: "Attack-path narrative and joint review with the defensive team".into(),
            half_days: 0,
            price_usd: 0,
        },
        retest_line(extended_retest),
    ];

    Ok(Quote {
        client: client.trim().to_string(),
        tier: "Adversary Simulation".into(),
        scope: format!(
            "Objective-based campaign, {weeks} week(s) — {}",
            campaign.label()
        ),
        items: with_optional_retest(items, extended_retest),
        expedited,
        extended_retest,
    })
}

/// The retest that ships with every engagement. Priced at zero because it is
/// genuinely included, not discounted to zero on the invoice.
fn retest_line(_extended: bool) -> LineItem {
    LineItem {
        description: "Remediation retest of high/critical findings (30 days, included)".into(),
        half_days: 0,
        price_usd: 0,
    }
}

fn with_optional_retest(mut items: Vec<LineItem>, extended: bool) -> Vec<LineItem> {
    if extended {
        items.push(LineItem {
            description: "Extended retest window — 60 days".into(),
            half_days: 0,
            price_usd: EXTENDED_RETEST_FEE,
        });
    }
    items
}

/// Render a quote as a client-ready Statement of Work in Markdown.
///
/// `today` and `reference` are passed in rather than read from the clock or
/// derived from a hash: a proposal must regenerate byte-identically from the
/// same inputs, or two copies of "the same" SOW disagree and the signed one
/// cannot be reproduced.
#[must_use]
pub fn render_sow(quote: &Quote, today: &str, valid_until: &str, reference: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Statement of Work — {}\n", quote.tier);
    let _ = writeln!(s, "**Reference:** `{reference}`  ");
    let _ = writeln!(s, "**Client:** {}  ", quote.client);
    let _ = writeln!(s, "**Supplier:** PlausiDen LLC  ");
    let _ = writeln!(s, "**Issued:** {today}  ");
    let _ = writeln!(s, "**Valid until:** {valid_until}\n");
    let _ = writeln!(s, "---\n");

    let _ = writeln!(s, "## 1. Scope\n");
    let _ = writeln!(s, "- **Engagement:** {}", quote.tier);
    let _ = writeln!(s, "- **Targets:** {}", quote.scope);
    let _ = writeln!(
        s,
        "- **Estimated effort:** {}\n",
        quote.total_effort_label()
    );
    let _ = writeln!(
        s,
        "Anything not listed above is out of scope. Adding targets changes the \
         price and the schedule, and is agreed in writing before work starts.\n"
    );

    let _ = writeln!(s, "## 2. Fees\n");
    let _ = writeln!(s, "| # | Item | Effort | Fee |");
    let _ = writeln!(s, "| :-- | :-- | :-- | --: |");
    for (i, item) in quote.items.iter().enumerate() {
        let fee = if item.price_usd == 0 {
            "Included".to_string()
        } else {
            format!("${}", thousands(item.price_usd))
        };
        let _ = writeln!(
            s,
            "| {:02} | {} | {} | {} |",
            i + 1,
            item.description,
            item.effort_label(),
            fee
        );
    }
    if quote.expedited {
        let _ = writeln!(
            s,
            "| — | Expedited scheduling surcharge ({EXPEDITED_SURCHARGE_PCT}%) | — | ${} |",
            thousands(quote.surcharge_usd())
        );
    }
    let _ = writeln!(
        s,
        "| | **Total** | **{}** | **${}** |\n",
        quote.total_effort_label(),
        thousands(quote.total_usd())
    );
    let _ = writeln!(
        s,
        "Fees are in USD, invoiced 50% at signature and 50% on delivery of the \
         final report. The retest is included at no extra cost.\n"
    );

    let _ = writeln!(s, "## 3. What you receive\n");
    let _ = writeln!(
        s,
        "1. **Executive summary** — what the risk means for the business, in plain language."
    );
    let _ = writeln!(
        s,
        "2. **Technical report** — each finding with severity, evidence, the steps to \
         reproduce it, and specific remediation advice."
    );
    let _ = writeln!(
        s,
        "3. **Attestation letter** — a one-page confirmation the assessment took place, \
         suitable for your own customers and auditors."
    );
    let _ = writeln!(
        s,
        "4. **Retest** — we re-check every high and critical finding once you have fixed \
         it, and reissue the attestation.\n"
    );

    let _ = writeln!(s, "## 4. How we work\n");
    let _ = writeln!(
        s,
        "- Testing happens only against the systems listed above, in an agreed window, \
         from addresses we tell you in advance."
    );
    let _ = writeln!(
        s,
        "- We do not run denial-of-service or deliberately destructive tests."
    );
    let _ = writeln!(
        s,
        "- If we find a critical issue, we tell you immediately rather than saving it \
         for the report."
    );
    let _ = writeln!(
        s,
        "- If we encounter real personal or financial data, we stop, record only enough \
         to prove the issue, and notify you.\n"
    );
    let _ = writeln!(
        s,
        "You confirm you own these systems, or are authorised to have them tested.\n"
    );

    let _ = writeln!(s, "## 5. Acceptance\n");
    let _ = writeln!(s, "| For {} | For PlausiDen LLC |", quote.client);
    let _ = writeln!(s, "| :-- | :-- |");
    let _ = writeln!(s, "| Signature: | Signature: |");
    let _ = writeln!(s, "| Name: | Name: |");
    let _ = writeln!(s, "| Title: | Title: |");
    let _ = writeln!(s, "| Date: | Date: {today} |");
    s
}

/// Format a whole-dollar amount with thousands separators.
#[must_use]
pub fn thousands(n: u32) -> String {
    let d = n.to_string();
    let mut out = String::with_capacity(d.len() + d.len() / 3);
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_always_equals_the_sum_of_its_printed_lines() {
        // The property that matters on a signed document: a client adding up
        // the column must reach the printed total. Checked across the whole
        // option matrix, not one happy path.
        for expedited in [false, true] {
            for extended in [false, true] {
                for c in [Complexity::Standard, Complexity::Moderate, Complexity::High] {
                    let q =
                        quote_web("Acme", "https://app", 30, 2, c, expedited, extended).unwrap();
                    let line_sum: u32 = q.items.iter().map(|i| i.price_usd).sum();
                    assert_eq!(q.subtotal_usd(), line_sum, "subtotal must match lines");
                    assert_eq!(
                        q.total_usd(),
                        line_sum + q.surcharge_usd(),
                        "total must be lines + surcharge only"
                    );
                }
            }
        }
    }

    #[test]
    fn rush_surcharge_does_not_apply_to_the_retest_add_on() {
        // The retest window is a fixed fee for a fixed service; charging a rush
        // premium on it would be billing a hurry that does not exist.
        let plain = quote_web(
            "Acme",
            "https://app",
            30,
            2,
            Complexity::Standard,
            true,
            false,
        )
        .unwrap();
        let with_retest = quote_web(
            "Acme",
            "https://app",
            30,
            2,
            Complexity::Standard,
            true,
            true,
        )
        .unwrap();
        assert_eq!(
            plain.surcharge_usd(),
            with_retest.surcharge_usd(),
            "surcharge must ignore the retest fee"
        );
        assert_eq!(
            with_retest.total_usd(),
            plain.total_usd() + EXTENDED_RETEST_FEE
        );
    }

    #[test]
    fn complexity_raises_price_and_never_lowers_it() {
        let s = quote_web("A", "u", 40, 3, Complexity::Standard, false, false).unwrap();
        let m = quote_web("A", "u", 40, 3, Complexity::Moderate, false, false).unwrap();
        let h = quote_web("A", "u", 40, 3, Complexity::High, false, false).unwrap();
        assert!(s.total_usd() < m.total_usd(), "moderate must cost more");
        assert!(m.total_usd() < h.total_usd(), "high must cost more");
    }

    #[test]
    fn bulk_hosts_scale_sub_linearly_but_never_get_cheaper_in_total() {
        // Doubling the hosts must cost more overall, yet less than double —
        // that is the whole point of the volume discount.
        let a = quote_infra("A", 16, 32, 1, Complexity::Standard, false, false).unwrap();
        let b = quote_infra("A", 32, 64, 1, Complexity::Standard, false, false).unwrap();
        assert!(b.total_usd() > a.total_usd(), "more hosts must cost more");
        assert!(
            b.total_usd() < a.total_usd() * 2,
            "bulk must be cheaper per host"
        );
    }

    #[test]
    fn empty_or_unnamed_scope_is_refused_rather_than_priced_at_zero() {
        // A $0 quote for "nothing" is the kind of output that gets emailed to a
        // client by accident. Refuse it at the boundary.
        assert_eq!(
            quote_web("A", "u", 0, 1, Complexity::Standard, false, false),
            Err(QuoteError::EmptyScope)
        );
        assert_eq!(
            quote_infra("A", 0, 0, 0, Complexity::Standard, false, false),
            Err(QuoteError::EmptyScope)
        );
        assert_eq!(
            quote_web("   ", "u", 5, 1, Complexity::Standard, false, false),
            Err(QuoteError::MissingClient)
        );
        assert_eq!(
            quote_campaign("A", 0, Campaign::AssumeBreach, false, false),
            Err(QuoteError::CampaignWeeks(0))
        );
        assert_eq!(
            quote_campaign("A", 99, Campaign::AssumeBreach, false, false),
            Err(QuoteError::CampaignWeeks(99))
        );
    }

    #[test]
    fn a_typo_in_complexity_is_rejected_not_silently_discounted() {
        assert!(Complexity::parse("hgih").is_err());
        assert_eq!(Complexity::parse("HIGH").unwrap(), Complexity::High);
        assert!(Campaign::parse("nonsense").is_err());
        assert_eq!(
            Campaign::parse("external-entry").unwrap(),
            Campaign::ExternalEntry
        );
    }

    #[test]
    fn the_same_inputs_render_the_same_document() {
        // A proposal must be reproducible: regenerating a sent SOW has to give
        // back the identical bytes, so the signed copy can always be rebuilt.
        let q = quote_web(
            "Acme",
            "https://app",
            30,
            2,
            Complexity::Standard,
            false,
            false,
        )
        .unwrap();
        let a = render_sow(&q, "2026-08-14", "2026-09-13", "PLD-SOW-0001");
        let b = render_sow(&q, "2026-08-14", "2026-09-13", "PLD-SOW-0001");
        assert_eq!(a, b);
        assert!(a.contains("PLD-SOW-0001"));
        assert!(a.contains("Acme"));
    }

    #[test]
    fn campaign_price_is_the_weekly_rate_times_the_weeks() {
        let q = quote_campaign("A", 2, Campaign::ExternalEntry, false, false).unwrap();
        assert_eq!(q.total_usd(), 9_500 * 2);
        assert_eq!(q.total_effort_label(), "10 days");
    }

    #[test]
    fn effort_labels_read_correctly_for_half_days() {
        assert_eq!(
            LineItem {
                description: String::new(),
                half_days: 3,
                price_usd: 0
            }
            .effort_label(),
            "1.5 days"
        );
        assert_eq!(
            LineItem {
                description: String::new(),
                half_days: 4,
                price_usd: 0
            }
            .effort_label(),
            "2 days"
        );
        assert_eq!(
            LineItem {
                description: String::new(),
                half_days: 0,
                price_usd: 0
            }
            .effort_label(),
            "—"
        );
    }

    #[test]
    fn money_formats_with_separators() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_600), "1,600");
        assert_eq!(thousands(10_400), "10,400");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn worked_example_is_the_rate_card_arithmetic_end_to_end() {
        // 30 endpoints, 2 roles, standard complexity:
        //   1.5d scaffold + (30 × 0.15)d endpoints + 0.5d second role = 6.5d
        //   assessment, plus the flat $1,200 scoping/reporting fee.
        //
        // NOTE for anyone comparing this to the marketing rate card: an early
        // draft of the sample SOW showed 4.5 days of execution for this exact
        // scope and a $10,400 total. That figure counted only the per-endpoint
        // time and dropped the scaffold and the role matrix, so it under-quoted
        // this scope by $1,200. The formula below is the one that holds; the
        // sample table is what needed correcting.
        let q = quote_web(
            "Acme",
            "https://app",
            30,
            2,
            Complexity::Standard,
            false,
            false,
        )
        .unwrap();
        assert_eq!(q.items[1].half_days, 13, "6.5 days of assessment");
        assert_eq!(q.items[1].price_usd, 10_400);
        assert_eq!(
            q.subtotal_usd(),
            11_600,
            "assessment + flat scoping/reporting fee"
        );
        assert_eq!(q.total_effort_label(), "7.5 days");
        assert_eq!(q.total_usd(), 11_600);
    }
}
