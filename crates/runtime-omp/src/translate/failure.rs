use super::*;

impl Translator {
    /// Remember an error already shown this turn (dedupe input for
    /// `prompt_error_events`).
    pub fn note_error_notice(&mut self, message: &str) {
        self.last_error_notice = Some(message.to_string());
    }

    /// The terminal prompt failure as a UI notice, once per turn. The
    /// assistant error frame may already have reported the same text, so
    /// repeat deliveries of the same message are suppressed.
    pub fn prompt_error_events(&mut self, result: &omp_rpc::PromptResultEvent) -> Translated {
        let Some(error) = &result.error else {
            return Translated { events: Vec::new() };
        };
        if self.last_error_notice.as_deref() == Some(error.message.as_str())
            && error.http_status.is_none()
            && !error.retryable
        {
            return Translated { events: Vec::new() };
        }
        self.last_error_notice = Some(error.message.clone());
        let mut detail = error.message.trim().to_owned();
        if detail.is_empty() {
            detail = "模型服务返回错误".to_string();
        }
        if let Some(status) = error.http_status {
            detail.push_str(&format!("（HTTP {status}）"));
        }
        let code = if error.http_status == Some(403)
            || detail.to_ascii_lowercase().contains("regionerror")
        {
            detail.push_str("。请检查模型访问权限和可用区域，或切换模型。");
            "model.access-denied"
        } else if error.retryable {
            detail.push_str("，可稍后重试");
            "model.retryable"
        } else {
            "model.rejected"
        };
        self.notice(NoticeLevel::Error, &detail, Some(code.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_denied_region_requires_a_model_change_even_if_the_error_is_marked_retryable() {
        let event: omp_rpc::PromptResultEvent = serde_json::from_value(serde_json::json!({
            "status":"error","agentInvoked":true,"sessionSettled":true,
            "error":{"message":"RegionError","httpStatus":403,"retryable":true}
        }))
        .unwrap();
        let mut translator = Translator::new();
        translator.note_error_notice("RegionError");
        let events = translator.prompt_error_events(&event).events;
        let RuntimeEvent::Notice { notice } = &events[0] else {
            panic!()
        };
        assert_eq!(notice.code.as_deref(), Some("model.access-denied"));
        assert!(notice.message.contains("切换模型") && notice.message.contains("403"));
        assert!(!notice.message.contains("稍后重试"));
    }
}
