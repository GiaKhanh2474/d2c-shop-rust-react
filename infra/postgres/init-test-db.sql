-- Runs once when the PostgreSQL volume is first created: a separate database for the
-- integration tests (backend/tests/db_integration.rs) so they never touch application data.
SELECT format('CREATE DATABASE %I OWNER %I', current_database() || '_test', current_user)
\gexec
