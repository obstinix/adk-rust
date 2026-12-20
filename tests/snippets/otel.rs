pub mod export {
    // --8<-- [start:otel]
    use adkit::telemetry::otel;
    use tracing_subscriber::layer::SubscriberExt;

    fn init_tracing() -> adkit::Result<otel::TracerProvider> {
        // Sends to OTEL_EXPORTER_OTLP_ENDPOINT, or http://localhost:4318/v1/traces.
        let provider = otel::otlp_tracer_provider("support-agent", None)?;
        let subscriber = tracing_subscriber::registry().with(otel::layer(&provider));
        tracing::subscriber::set_global_default(subscriber)
            .map_err(|e| adkit::Error::Configuration(e.to_string()))?;
        Ok(provider) // call provider.shutdown() before exiting to flush spans
    }
    // --8<-- [end:otel]
}
