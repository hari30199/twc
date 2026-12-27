-- Catalog only. No staff, login secrets or session material.
INSERT INTO admin_permissions (code, reserved) VALUES
    ('staff.manage', true), ('roles.manage', true), ('roles.assign', true),
    ('staff.read', false), ('roles.read', false), ('audit.read', false),
    ('users.manage', false), ('verification.review', false), ('professionals.manage', false),
    ('content.moderate', false), ('trips.moderate', false), ('safety.review', false),
    ('support.manage', false), ('billing.manage', false), ('marketing.manage', false),
    ('analytics.read', false);

INSERT INTO admin_roles (system_key, name) VALUES
    ('super_admin', 'Super Admin'), ('admin', 'Admin'), ('user_manager', 'User Manager'),
    ('verification_officer', 'Verification Officer'), ('professional_manager', 'Professional Manager'),
    ('content_moderator', 'Content Moderator'), ('trip_moderator', 'Trip Moderator'),
    ('safety_officer', 'Safety Officer'), ('support_agent', 'Support Agent'),
    ('billing_manager', 'Billing Manager'), ('marketing_manager', 'Marketing Manager'),
    ('analyst', 'Analyst'), ('auditor', 'Auditor');

INSERT INTO admin_role_permissions (role_id, permission)
SELECT r.id, p.code FROM admin_roles r CROSS JOIN admin_permissions p
WHERE r.system_key = 'super_admin' OR (r.system_key = 'admin' AND NOT p.reserved);

INSERT INTO admin_role_permissions (role_id, permission)
SELECT r.id, grants.permission FROM (VALUES
    ('user_manager','users.manage'), ('verification_officer','verification.review'),
    ('professional_manager','professionals.manage'), ('content_moderator','content.moderate'),
    ('trip_moderator','trips.moderate'), ('safety_officer','safety.review'),
    ('support_agent','support.manage'), ('billing_manager','billing.manage'),
    ('marketing_manager','marketing.manage'), ('analyst','analytics.read'),
    ('auditor','audit.read'), ('auditor','staff.read'), ('auditor','roles.read')
) grants(system_key,permission) JOIN admin_roles r USING (system_key);
