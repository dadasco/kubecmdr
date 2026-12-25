//! Visual state for an unsaved draft. Search never moves the input selection
//! or adds an entry to the undo history.
use super::{Buffer, Diagnostic};
use crate::{
    inspection::Syntax,
    text_search::{Hits, pattern},
};
use regex::Regex;
use std::{ops::Range, sync::Arc};

pub struct DraftView {
    baseline: Arc<str>,
    dirty: Vec<bool>,
    error: Option<Diagnostic>,
    pub syntax: Syntax,
    query: String,
    sensitive: bool,
    pattern: Option<Regex>,
    hits: Hits,
    index: usize,
    active: Option<Range<usize>>,
}

impl DraftView {
    pub fn new(text: &str, baseline: Arc<str>) -> Self {
        let mut view = Self {
            baseline,
            dirty: vec![],
            error: None,
            syntax: Syntax::default(),
            query: String::new(),
            sensitive: false,
            pattern: None,
            hits: Hits::default(),
            index: 0,
            active: None,
        };
        view.changed(text);
        view
    }

    pub fn report(&mut self, error: Diagnostic, buffer: &Buffer, text: &str) -> Option<usize> {
        self.error = Some(error);
        error.offset(buffer, text)
    }
    pub fn error(&self) -> Option<Diagnostic> {
        self.error
    }
    pub fn clear_error(&mut self) {
        self.error = None;
    }
    pub fn changed(&mut self, text: &str) {
        self.clear_error();
        self.syntax = Syntax::new(text);
        self.dirty.clear();
        if self.baseline.as_ref() != text {
            // Compare aligned lines like the React gutter. Ignore the unchanged
            // suffix shifted by an insertion/deletion, including the final blank.
            let mut original = self.baseline.split('\n');
            let mut inserted = false;
            self.dirty.extend(text.split('\n').map(|s| {
                let prior = original.next();
                inserted |= prior.is_none();
                Some(s) != prior
            }));
            let removed = original.next().is_some();
            if removed || inserted {
                let tail = text
                    .rsplit('\n')
                    .zip(self.baseline.rsplit('\n'))
                    .take_while(|(a, b)| a == b)
                    .count();
                let boundary = self.dirty.len() - tail;
                self.dirty[boundary..].fill(false);
                if removed && !self.dirty[..boundary].contains(&true) {
                    let marker = boundary.min(self.dirty.len() - 1);
                    self.dirty[marker] = true;
                }
            }
        }
        self.reindex(text);
    }
    pub fn dirty(&self, row: usize) -> bool {
        self.dirty.get(row).copied().unwrap_or_default()
    }

    pub fn search(&mut self, text: &str, query: &str, sensitive: bool) -> bool {
        if query == self.query && sensitive == self.sensitive {
            return false;
        }
        self.query = query.to_owned();
        self.sensitive = sensitive;
        self.pattern = pattern(query, sensitive);
        self.active = None;
        self.reindex(text);
        true
    }
    fn reindex(&mut self, text: &str) {
        let start = self.active.take().map_or(0, |r| r.start);
        self.hits = self
            .pattern
            .as_ref()
            .map(|p| Hits::new(p, text))
            .unwrap_or_default();
        self.index = 0;
        if let Some(p) = &self.pattern
            && let Some((index, hit)) = self
                .hits
                .locate(p, text, None, start)
                .or_else(|| self.hits.locate(p, text, Some(0), 0))
        {
            self.index = index;
            self.active = Some(hit);
        }
    }
    pub fn status(&self) -> String {
        if self.query.is_empty() {
            String::new()
        } else if self.pattern.is_none() {
            "Search too long".into()
        } else if self.active.is_none() {
            "No matches".into()
        } else {
            format!("{} of {}", self.index + 1, self.hits.count)
        }
    }
    pub fn active(&self) -> Option<Range<usize>> {
        self.active.clone()
    }
    pub fn advance(&mut self, text: &str, previous: bool) {
        let count = self.hits.count;
        if let Some(pattern) = &self.pattern
            && count > 0
        {
            self.index = (self.index + if previous { count - 1 } else { 1 }) % count;
            self.active = self
                .hits
                .locate(pattern, text, Some(self.index), 0)
                .map(|(_, r)| r);
        }
    }
    pub fn marks(&self, text: &str, line: Range<usize>) -> Vec<(Range<usize>, bool)> {
        let Some(p) = &self.pattern else {
            return vec![];
        };
        let mut marks: Vec<(Range<usize>, bool)> = Vec::new();
        for (i, hit) in self.hits.intersections(p, text, &line) {
            let span = hit.start.saturating_sub(line.start)..hit.end.min(line.end) - line.start;
            if i != self.index
                && let Some((last, false)) = marks.last_mut()
                && last.end == span.start
            {
                last.end = span.end;
            } else {
                marks.push((span, i == self.index));
            }
        }
        marks
    }
}
