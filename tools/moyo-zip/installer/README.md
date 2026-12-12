# Arke Moyo ZIP installer

This independent per-user install packages the exact x64 application tested from source `d63410a81211915673a6f4ae1e6d71917020b89c` (Actions artifact 16595623224). Windows CI checks artifact integrity, setup, app registration and removal. The pinned artifact expires; for future builds, update the artifact ID and SHA-256 after validating the new portable build.

Run the setup EXE. The installed entry is Arke Moyo ZIP in the Start menu. Official and portable builds are unaffected. Windows Settings → Default apps → .zip can select Arke Moyo ZIP (Installed) for opening files from Chrome. The installer never selects a default. Portable settings are not imported. Inno Setup packages the notices and corresponding source link. To remove, use Settings → Installed apps.
