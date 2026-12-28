//! Metrics and traces, sent with OTLP over HTTP. Nothing is set up
//! unless an endpoint is configured.

use std::sync::Arc;
use std::time::Duration;

use kakarot::{Error, Result};
use opentelemetry::global;
use opentelemetry_http::{Bytes, HttpError, Request, Response};
use opentelemetry_otlp::{MetricExporter, SpanExporter, WithHttpConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::SdkTracerProvider;
use ureq::Agent;

use crate::clicks_worker::ClickQueue;

/// The HTTP client the exporters use. They call it on threads of their
/// own, so it may block.
#[derive(Debug, Clone)]
struct Blocking(Agent);

#[async_trait::async_trait]
impl opentelemetry_http::HttpClient for Blocking {
    async fn send_bytes(
        &self,
        request: Request<Bytes>,
    ) -> std::result::Result<Response<Bytes>, HttpError> {
        let (parts, body) = request.into_parts();
        let mut out = self.0.post(parts.uri.to_string());
        for (name, value) in &parts.headers {
            out = out.header(name, value);
        }
        let mut answer = out.send(&body[..])?;
        let bytes = answer.body_mut().read_to_vec()?;
        Ok(Response::builder()
            .status(answer.status())
            .body(Bytes::from(bytes))?)
    }
}

/// Sends what is left when it stops.
pub struct Telemetry(Option<(SdkTracerProvider, SdkMeterProvider)>);

impl Telemetry {
    /// Send to `endpoint`, if there is one. The exporters read the other
    /// `OTEL_EXPORTER_OTLP_*` variables themselves.
    ///
    /// # Errors
    /// When the endpoint is not an address.
    pub fn start(endpoint: Option<&str>) -> Result<Telemetry> {
        if endpoint.is_none() {
            return Ok(Telemetry(None));
        }
        let config = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build();
        let client = Blocking(Agent::new_with_config(config));
        let failed = |e: opentelemetry_otlp::ExporterBuildError| {
            Error::internal_msg(format!("set up OTEL_EXPORTER_OTLP_ENDPOINT: {e}"))
        };
        let resource = Resource::builder().with_service_name("short").build();
        let spans = SpanExporter::builder()
            .with_http()
            .with_http_client(client.clone())
            .build()
            .map_err(failed)?;
        let metrics = MetricExporter::builder()
            .with_http()
            .with_http_client(client)
            .build()
            .map_err(failed)?;
        let tracer = SdkTracerProvider::builder()
            .with_batch_exporter(spans)
            .with_resource(resource.clone())
            .build();
        let meter = SdkMeterProvider::builder()
            .with_periodic_exporter(metrics)
            .with_resource(resource)
            .build();
        global::set_text_map_propagator(TraceContextPropagator::new());
        global::set_tracer_provider(tracer.clone());
        global::set_meter_provider(meter.clone());
        Ok(Telemetry(Some((tracer, meter))))
    }

    /// Send what is left. This blocks.
    pub fn stop(&self) {
        if let Some((tracer, meter)) = &self.0 {
            let _ = tracer.shutdown();
            let _ = meter.shutdown();
        }
    }
}

/// Report clicks that were dropped because the disk could not keep up.
pub fn watch_queue(queue: &Arc<ClickQueue>) {
    let queue = queue.clone();
    // The meter provider keeps the callback.
    let _ = global::meter("short")
        .u64_observable_counter("short.clicks.dropped")
        .with_description("Clicks not stored because the queue was full.")
        .with_callback(move |o| o.observe(queue.dropped(), &[]))
        .build();
}
