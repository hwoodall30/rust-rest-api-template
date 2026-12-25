CREATE TABLE orders (
    id         UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    widget_id  UUID        NOT NULL REFERENCES widgets (id),
    quantity   BIGINT      NOT NULL CHECK (quantity > 0),
    -- The caller's subject from the token verifier.
    placed_by  TEXT        NOT NULL,
    status     TEXT        NOT NULL DEFAULT 'placed' CHECK (status IN ('placed', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX orders_widget_id_idx ON orders (widget_id);
CREATE INDEX orders_placed_by_idx ON orders (placed_by);
