## B. Media extraction to Vault
1. Import connectors detect media paths/URLs.
2. Media bytes are stored in Iroh Blobs (or resolved from `blob:` hash).
3. A `VaultFile` metadata entry is written to Iroh Docs.
4. Vault UI lists from `vault_list_files` and streams bytes via `vault_get_file_data`.
