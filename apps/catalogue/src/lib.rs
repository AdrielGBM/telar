telar::app!(
    theme::AppTheme,
    {
        theme::register_modes();
        telar::set_theme(theme::AppTheme::light());
        telar_i18n::install();
    },
    telar::AppConfig::default(),
    app::Root
);

#[cfg(all(test, feature = "tooling"))]
#[path = "costs.test.rs"]
mod cost_tests;

#[cfg(all(test, feature = "tooling"))]
#[path = "lib.test.rs"]
mod tests;
