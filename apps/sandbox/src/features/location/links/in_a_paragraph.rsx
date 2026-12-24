[view]
text page_anchor:"paragraph-links" font_size:14 color:$theme.ink
    span "A run of a paragraph can link too: read "
    span "the Telar repository" to:external("https://github.com/AdrielGBM/telar") color:$theme.primary
    span ", or "
    span "come back to this paragraph" to:page_anchor("paragraph-links") color:$theme.primary font_weight:600
    span " without leaving the sentence."
