CREATE TABLE {user} (
    {user.id} VARCHAR(36) PRIMARY KEY NOT NULL,
    {user.name} VARCHAR(255) NOT NULL,
    {user.email} VARCHAR(255) UNIQUE,
    {user.email_verified} SMALLINT NOT NULL DEFAULT 0,
    {user.image} TEXT,
    {user.created_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    {user.updated_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')
);

CREATE TABLE {session} (
    {session.id} VARCHAR(36) PRIMARY KEY NOT NULL,
    {session.user_id} VARCHAR(36) NOT NULL,
    {session.token_hash} VARCHAR(255) NOT NULL UNIQUE,
    {session.expires_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL,
    {session.lifetime} BIGINT NOT NULL,
    {session.ip_address} TEXT,
    {session.user_agent} TEXT,
    {session.created_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    {session.updated_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    CONSTRAINT {#fk_[session]_[session.user_id]}
        FOREIGN KEY ({session.user_id}) REFERENCES {user}({user.id}) ON DELETE CASCADE
);

CREATE TABLE {account} (
    {account.id} VARCHAR(36) PRIMARY KEY NOT NULL,
    {account.user_id} VARCHAR(36) NOT NULL,
    {account.account_id} VARCHAR(255) NOT NULL,
    {account.provider_id} VARCHAR(255) NOT NULL,
    {account.access_token} TEXT,
    {account.refresh_token} TEXT,
    {account.access_token_expires_at} TIMESTAMP(6) WITHOUT TIME ZONE,
    {account.refresh_token_expires_at} TIMESTAMP(6) WITHOUT TIME ZONE,
    {account.refresh_locked_until} TIMESTAMP(6) WITHOUT TIME ZONE,
    {account.scope} TEXT,
    {account.id_token} TEXT,
    {account.password_hash} TEXT,
    {account.created_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    {account.updated_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    CONSTRAINT {#fk_[account]_[account.user_id]}
        FOREIGN KEY ({account.user_id}) REFERENCES {user}({user.id}) ON DELETE CASCADE
);

CREATE UNIQUE INDEX {#idx_[account]_provider_account}
    ON {account}({account.provider_id}, {account.account_id});

CREATE TABLE {verification} (
    {verification.id} VARCHAR(36) PRIMARY KEY NOT NULL,
    {verification.identifier} VARCHAR(255) NOT NULL,
    {verification.value} TEXT NOT NULL,
    {verification.user_id} VARCHAR(36),
    {verification.purpose} VARCHAR(255) NOT NULL,
    {verification.expires_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL,
    {verification.created_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    {verification.updated_at} TIMESTAMP(6) WITHOUT TIME ZONE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC'),
    CONSTRAINT {#fk_[verification]_[verification.user_id]}
        FOREIGN KEY ({verification.user_id}) REFERENCES {user}({user.id}) ON DELETE CASCADE
);

CREATE INDEX {#idx_[session]_[session.user_id]} ON {session}({session.user_id});
CREATE INDEX {#idx_[session]_[session.expires_at]} ON {session}({session.expires_at});
CREATE INDEX {#idx_[account]_[account.user_id]} ON {account}({account.user_id});
CREATE INDEX {#idx_[verification]_[verification.identifier]} ON {verification}({verification.identifier});
CREATE INDEX {#idx_[verification]_[verification.user_id]} ON {verification}({verification.user_id});
CREATE INDEX {#idx_[verification]_[verification.expires_at]} ON {verification}({verification.expires_at});
