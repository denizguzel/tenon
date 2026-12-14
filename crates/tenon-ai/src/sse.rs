//! Server-sent events, read line by line.

/// One event: its `event:` name (if any) and its `data:` lines joined with newlines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SseEvent {
    pub(crate) event: Option<String>,
    pub(crate) data: String,
}

/// Collects lines into events. Feed it every line of the stream without its line ending.
#[derive(Debug, Default)]
pub(crate) struct SseParser {
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    /// Takes one line; returns an event when the line ends one (a blank line).
    pub(crate) fn line(&mut self, line: &str) -> Option<SseEvent> {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            return self.dispatch();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => self.data.push(value.to_owned()),
            _ => {}
        }
        None
    }

    /// Ends the stream; returns an event left without its closing blank line.
    pub(crate) fn finish(&mut self) -> Option<SseEvent> {
        self.dispatch()
    }

    fn dispatch(&mut self) -> Option<SseEvent> {
        let event = self.event.take();
        if self.data.is_empty() {
            return None;
        }
        let data = std::mem::take(&mut self.data).join("\n");
        Some(SseEvent { event, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Vec<SseEvent> {
        let mut parser = SseParser::default();
        let mut events: Vec<SseEvent> = text.split('\n').filter_map(|l| parser.line(l)).collect();
        events.extend(parser.finish());
        events
    }

    #[test]
    fn named_events_and_comments() {
        let events = parse(
            ": keep-alive\nevent: ping\ndata: {}\n\nevent: content_block_delta\r\ndata: {\"a\":1}\r\n\r\n",
        );
        assert_eq!(
            events,
            vec![
                SseEvent {
                    event: Some("ping".into()),
                    data: "{}".into()
                },
                SseEvent {
                    event: Some("content_block_delta".into()),
                    data: "{\"a\":1}".into()
                },
            ]
        );
    }

    #[test]
    fn multi_line_data_and_unterminated_last_event() {
        let events = parse("data: one\ndata:two\n\ndata: [DONE]");
        assert_eq!(events[0].data, "one\ntwo");
        assert_eq!(events[0].event, None);
        assert_eq!(events[1].data, "[DONE]");
    }

    #[test]
    fn event_without_data_is_dropped() {
        assert!(parse("event: nothing\n\n").is_empty());
    }
}
