CREATE TABLE users (
    id               uuid PRIMARY KEY,
    phone            text NOT NULL UNIQUE,
    display_name     text CHECK (char_length(display_name) BETWEEN 1 AND 50),
    account_status   text NOT NULL DEFAULT 'active'
        CHECK (account_status IN ('active', 'suspended')),
    identity_status  text NOT NULL DEFAULT 'not_started'
        CHECK (identity_status IN ('not_started', 'pending', 'under_review', 'verified', 'rejected', 'expired', 'revoked')),
    -- True when the current status came from the mock provider; never trusted in production.
    identity_is_mock boolean NOT NULL DEFAULT false,
    created_at       timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE otp_challenges (
    id          uuid PRIMARY KEY,
    phone       text NOT NULL,
    code_hash   text NOT NULL,
    attempts    integer NOT NULL DEFAULT 0,
    created_at  timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz
);
CREATE INDEX otp_challenges_phone_created ON otp_challenges (phone, created_at DESC);

CREATE TABLE sessions (
    id         uuid PRIMARY KEY,
    user_id    uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash text NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz
);
CREATE INDEX sessions_user ON sessions (user_id);

-- Audit trail: status changes only, never document details.
CREATE TABLE identity_events (
    id          uuid PRIMARY KEY,
    user_id     uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    from_status text NOT NULL,
    to_status   text NOT NULL,
    provider    text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX identity_events_user ON identity_events (user_id, created_at);
