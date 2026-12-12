// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Structured diagnostics for operational transitions. A producer owns its typed
//! payload. The same record can be emitted through tracing or serialized into
//! a launcher receipt. See docs/DIAGNOSTICS.md for the compatibility rules.
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warn,
    Error,
}

pub trait Diagnostic: Serialize {
    /// Stable, machine-readable name, such as "race.finished".
    const NAME: &'static str;
    const SEVERITY: Severity = Severity::Info;

    fn severity(&self) -> Severity {
        Self::SEVERITY
    }

    fn record(&self) -> Record<'_, Self> {
        Record {
            schema: 1,
            event: Self::NAME,
            severity: self.severity(),
            fields: self,
        }
    }

    /// The subscriber supplies the timestamp. Serialization runs only when
    /// the subscriber formats an enabled event. No global sink is installed here.
    fn emit(&self) {
        let record = self.record();
        match record.severity {
            Severity::Info => {
                tracing::info!(target: "afterhours::diagnostics", diagnostic = %record)
            }
            Severity::Warn => {
                tracing::warn!(target: "afterhours::diagnostics", diagnostic = %record)
            }
            Severity::Error => {
                tracing::error!(target: "afterhours::diagnostics", diagnostic = %record)
            }
        }
    }
}

#[derive(Serialize)]
pub struct Record<'a, T: ?Sized> {
    schema: u8,
    event: &'static str,
    severity: Severity,
    fields: &'a T,
}

impl<T: Serialize + ?Sized> fmt::Display for Record<'_, T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match serde_json::to_string(self) {
            Ok(json) => out.write_str(&json),
            Err(_) => write!(out, "diagnostic serialization failed for {}", self.event),
        }
    }
}
