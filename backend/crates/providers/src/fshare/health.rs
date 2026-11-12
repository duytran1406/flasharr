//! `ProviderHealth` for an Fshare account: logs in with the same session code
//! the downloads use (bug B-FSH-06; legacy setup had its own login) and reports
//! the account type and VIP expiry (B-FSH-11). Legacy always reported healthy
//! (`specs/fshare.md` rule 58).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::HEALTH_CHECK_TIMEOUT,
    ports::{ProviderHealth, ProviderStatus},
};

use super::{
    client::AccountInfo,
    session::{Session, SessionManager},
};

/// Health of one Fshare account.
pub struct FshareHealth {
    sessions: Arc<SessionManager>,
}

impl FshareHealth {
    pub fn new(sessions: Arc<SessionManager>) -> Self {
        Self { sessions }
    }

    async fn status(&self) -> ProviderStatus {
        let started = Instant::now();
        let latency = || u64::try_from(started.elapsed().as_millis()).ok();
        let session = match self.sessions.session().await {
            Ok(session) => session,
            Err(error) => {
                return ProviderStatus {
                    healthy: false,
                    message: error.message().to_owned(),
                    latency_ms: latency(),
                }
            }
        };
        let message = match session {
            Session::Api(api) => match self.sessions.client().account(&api).await {
                Ok(account) => describe(&account),
                Err(error) => {
                    return ProviderStatus {
                        healthy: false,
                        message: error.message().to_owned(),
                        latency_ms: latency(),
                    }
                }
            },
            Session::Web(_) => {
                "Logged in through the Fshare website; account details are not available."
                    .to_owned()
            }
        };
        ProviderStatus {
            healthy: true,
            message,
            latency_ms: latency(),
        }
    }
}

#[async_trait]
impl ProviderHealth for FshareHealth {
    async fn check(&self) -> ProviderStatus {
        let limit = HEALTH_CHECK_TIMEOUT.saturating_sub(Duration::from_millis(500));
        match tokio::time::timeout(limit, self.status()).await {
            Ok(status) => status,
            Err(_) => ProviderStatus {
                healthy: false,
                message: "Fshare did not answer in time.".to_owned(),
                latency_ms: u64::try_from(limit.as_millis()).ok(),
            },
        }
    }
}

/// "VIP until 2026-12-31" or "Free account".
pub fn describe(account: &AccountInfo) -> String {
    match (account.premium, account.vip_until) {
        (true, Some(until)) => format!(
            "{} account, VIP until {}",
            account.account_type,
            utc_date(until)
        ),
        (true, None) => format!("{} account (VIP)", account.account_type),
        (false, _) => format!(
            "{} account, not VIP: downloads may be slow or refused",
            account.account_type
        ),
    }
}

/// `YYYY-MM-DD` of a Unix time in seconds, UTC (civil-from-days algorithm).
pub fn utc_date(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_formatted_in_utc() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(1_893_456_000), "2030-01-01");
        assert_eq!(utc_date(1_798_761_599), "2026-12-31");
        assert_eq!(utc_date(1_798_675_199), "2026-12-30");
    }

    #[test]
    fn descriptions_name_the_account_state() {
        let vip = AccountInfo {
            account_type: "Vip".into(),
            premium: true,
            vip_until: Some(1_893_456_000),
            traffic_used: None,
        };
        assert_eq!(describe(&vip), "Vip account, VIP until 2030-01-01");
        let free = AccountInfo {
            premium: false,
            vip_until: None,
            account_type: "Free".into(),
            ..vip
        };
        assert!(describe(&free).starts_with("Free account, not VIP"));
    }
}
