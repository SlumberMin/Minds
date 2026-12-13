//! A turn yield already includes all generations in that turn. Keep one
//! authoritative sample on the root agent, with a legacy per-call fallback.

use crate::{GenerationAttrs, Span, SpanEvent, SpanKind, now_micros};
use serde::{Deserialize, Serialize};

const TURN_USAGE: &str = "turn-usage";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUsage {
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}

impl TurnUsage {
    pub(crate) fn record(&self, events: &mut Vec<SpanEvent>) {
        let Ok(serde_json::Value::Object(attributes)) = serde_json::to_value(self) else {
            return;
        };
        events.retain(|event| event.name != TURN_USAGE);
        events.push(SpanEvent {
            name: TURN_USAGE.into(),
            timestamp: now_micros(),
            attributes,
        });
    }

    fn valid(self) -> Option<Self> {
        let fields = [
            self.input_tokens,
            self.output_tokens,
            self.cache_read_tokens,
            self.cache_write_tokens,
            self.total_tokens,
        ];
        (fields.iter().any(Option::is_some) && fields.iter().flatten().all(|v| *v >= 0))
            .then_some(self)
    }

    /// Do not silently fill a missing counter in a partial report with zero.
    pub(crate) fn plus(self, rhs: Self) -> Self {
        let add = |a: Option<i64>, b: Option<i64>| a?.checked_add(b?);
        Self {
            input_tokens: add(self.input_tokens, rhs.input_tokens),
            output_tokens: add(self.output_tokens, rhs.output_tokens),
            cache_read_tokens: add(self.cache_read_tokens, rhs.cache_read_tokens),
            cache_write_tokens: add(self.cache_write_tokens, rhs.cache_write_tokens),
            total_tokens: add(self.total_tokens, rhs.total_tokens),
        }
    }
}

#[derive(Default)]
pub(crate) struct Samples {
    // An invalid authoritative sample must not select a partial fallback.
    root: Option<Option<TurnUsage>>,
    generations: Option<TurnUsage>,
    incomplete: bool,
}

impl Samples {
    pub(crate) fn agent(&mut self, events: &[SpanEvent]) {
        for event in events.iter().filter(|event| event.name == TURN_USAGE) {
            let value = serde_json::Value::Object(event.attributes.clone());
            self.root = Some(
                serde_json::from_value::<TurnUsage>(value)
                    .ok()
                    .and_then(TurnUsage::valid),
            );
        }
    }

    pub(crate) fn generation(&mut self, attrs: &GenerationAttrs) {
        let usage = TurnUsage {
            input_tokens: attrs.input_tokens,
            output_tokens: attrs.output_tokens,
            cache_read_tokens: attrs.cache_read_tokens,
            cache_write_tokens: attrs.cache_write_tokens,
            total_tokens: None,
        };
        if usage.valid().is_some() {
            self.generations = Some(self.generations.map_or(usage, |prev| prev.plus(usage)));
        } else {
            self.incomplete = true;
        }
    }

    pub(crate) fn invalid(&mut self) {
        self.incomplete = true;
    }

    pub(crate) fn finish(self) -> Option<TurnUsage> {
        self.root.unwrap_or_else(|| {
            if self.incomplete {
                None
            } else {
                self.generations.and_then(TurnUsage::valid)
            }
        })
    }
}

pub fn for_trace(spans: &[Span]) -> Option<TurnUsage> {
    let mut samples = Samples::default();
    for span in spans {
        match &span.kind {
            SpanKind::Agent if span.parent_id.is_none() => samples.agent(&span.events),
            SpanKind::Generation(attrs) => samples.generation(attrs),
            _ => {}
        }
    }
    samples.finish()
}
