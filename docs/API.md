# TWC API

To start the API, see the [backend setup](../backend/README.md).

## Endpoints

| Method and path | Purpose |
| --- | --- |
| `GET /health` | Service and database check |
| `POST /v1/auth/otp/request` | `{phone}`. In development the reply includes `dev_code` |
| `POST /v1/auth/otp/verify` | `{phone, code}`. Returns a session token |
| `POST /v1/auth/logout` | Ends this session |
| `GET`, `PATCH /v1/me` | Own profile; `PATCH` takes `{display_name}` |
| `POST /v1/identity/mock` | `{status}`. Development only; set `pending`, then `verified` |

Send the token as `Authorization: Bearer <token>`. Handlers for protected actions
take the `VerifiedUser` extractor from `backend/crates/api/src/auth.rs`.

## Postman

Import `postman/TWC_API.postman_collection.json`, start the API with
`./scripts/dev.sh api`, then run the folders in order. The sign-in code and token are saved automatically.
Set `fixed_phone` to reuse one number instead of a random one per run.

To upload changes to the linked Postman workspace, edit the files in
`postman/collections/` and run `postman workspace push` from the project root.

Generate the [OpenAPI contract](../contracts/openapi/twc.json) with `backend/scripts/openapi.sh`. The contract includes development-only operations.

## Administrative endpoints

The [staff administration guide](../backend/docs/admin.md) covers the independent staff token and authorization policy. All administrative operations are under `/v1/admin`. See the [OpenAPI document](../contracts/openapi/twc.json) for path parameters, request bodies and examples.
