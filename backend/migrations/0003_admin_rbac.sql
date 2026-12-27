-- Independent security realm. No link to consumer accounts, sessions or identity checks.
CREATE TABLE admin_staff (
    id uuid PRIMARY KEY,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    enabled boolean NOT NULL DEFAULT true,
    token_hash text UNIQUE,
    token_expires_at timestamptz,
    CHECK ((token_hash IS NULL) = (token_expires_at IS NULL)),
    CHECK (enabled OR token_hash IS NULL)
);

CREATE TABLE admin_roles (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    system_key text UNIQUE,
    enabled boolean NOT NULL DEFAULT true,
    CHECK (system_key IS DISTINCT FROM 'super_admin' OR enabled)
);
CREATE UNIQUE INDEX admin_role_names ON admin_roles (lower(name));

CREATE TABLE admin_permissions (
    code text PRIMARY KEY,
    reserved boolean NOT NULL DEFAULT false
);
CREATE TABLE admin_role_permissions (
    role_id uuid NOT NULL REFERENCES admin_roles,
    permission text NOT NULL REFERENCES admin_permissions,
    PRIMARY KEY (role_id, permission)
);
CREATE TABLE admin_staff_roles (
    staff_id uuid NOT NULL REFERENCES admin_staff,
    role_id uuid NOT NULL REFERENCES admin_roles,
    expires_at timestamptz,
    PRIMARY KEY (staff_id, role_id)
);
CREATE INDEX admin_role_members ON admin_staff_roles (role_id, staff_id);
CREATE INDEX admin_audit_recent ON audit_log (id DESC) WHERE action LIKE 'admin.%';

CREATE VIEW admin_effective_roles AS
SELECT s.id AS staff_id, r.id AS role_id, r.system_key
FROM admin_staff s
JOIN admin_staff_roles a ON a.staff_id = s.id
JOIN admin_roles r ON r.id = a.role_id
WHERE s.enabled AND r.enabled
  AND (a.expires_at IS NULL OR a.expires_at > statement_timestamp());

-- A temporary grant must never be the last administrator.
CREATE FUNCTION admin_check_super_assignment() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.expires_at IS NOT NULL AND EXISTS (
        SELECT FROM admin_roles WHERE id = NEW.role_id AND system_key = 'super_admin'
    ) THEN
        RAISE EXCEPTION 'Super Admin must be permanent' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER admin_permanent_super BEFORE INSERT OR UPDATE ON admin_staff_roles
FOR EACH ROW EXECUTE FUNCTION admin_check_super_assignment();
