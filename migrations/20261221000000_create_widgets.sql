CREATE TABLE widgets (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    name       TEXT        NOT NULL,
    stock      BIGINT      NOT NULL DEFAULT 0 CHECK (stock >= 0),
    -- Optimistic lock: 1 on insert, incremented by every update.
    version    BIGINT      NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
