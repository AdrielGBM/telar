use crate::strings;

/// What a field says of a value outside its limits, by the limits it has.
pub(crate) struct LimitWords {
    from: &'static str,
    until: &'static str,
    within: &'static str,
}

impl LimitWords {
    pub(crate) const DATE: Self = Self {
        from: strings::DATE_FROM,
        until: strings::DATE_UNTIL,
        within: strings::DATE_WITHIN,
    };

    pub(crate) const TIME: Self = Self {
        from: strings::TIME_FROM,
        until: strings::TIME_UNTIL,
        within: strings::TIME_WITHIN,
    };

    /// The message naming the limits a value has, each written as a sentence names it: one of the two or both, or `None` for a value with neither.
    pub(crate) fn text(&self, min: Option<String>, max: Option<String>) -> Option<String> {
        Some(match (min, max) {
            (Some(min), Some(max)) => {
                strings::text_with(self.within, &[("min", &min), ("max", &max)])
            }
            (Some(min), None) => strings::text_with(self.from, &[("min", &min)]),
            (None, Some(max)) => strings::text_with(self.until, &[("max", &max)]),
            (None, None) => return None,
        })
    }
}
