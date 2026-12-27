# Account request flow

Axum authenticates the bearer token against PostgreSQL on each protected request. The extractor supplies the current user. Profile and identity use cases derive the target ID from that user. The application checks access for verified actions. The API mounts the mock provider only in development.

The application uses the domain Accounts interface. Its PostgreSQL adapter borrows the pool and maps SQLx rows to domain users. Login consumes the latest challenge and creates a session in one transaction. Incorrect attempts commit independently. Identity changes validate the locked row and append history before commit. Redis availability has no effect on the PostgreSQL OTP limits.

The API and worker share common settings and infrastructure. The worker runs cleanup separately with bounded concurrency. New features should follow the same dependency direction and add interfaces around real atomic operations.

All routes share 256 execution permits per process. The ten-second deadline includes waiting for a permit. The body limit is 64 KiB. Tune against measured workloads and the total PostgreSQL connection budget across processes.
