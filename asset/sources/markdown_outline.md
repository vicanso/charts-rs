# Hosted Rendering Architecture
## Edge Ingress
- TLS termination
- Rate limiter
- ETag & CDN cache lookup
## Worker Pool
- Dedicated spawn_blocking threads
- Thread-local RenderLimits
- Raster pixel budget guard
### Supported Languages
- Mermaid (19 diagram types)
- Graphviz DOT & D2
- PlantUML, C4, DBML, WaveDrom, svgbob
## Observability
- Stable error_codes()
- Bounded feature_tags() telemetry
