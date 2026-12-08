# Spec Delta — account/data-controls

## Purpose

The Account data surfaces: importing an external data archive, exporting the
user's Bytescape data, and account deletion (immediate or with a 30-day
restore window) — identity and data actions that live on Account, not Settings.

## ADDED Requirements

### Requirement: Data import entry point on Account
The Account screen SHALL provide the data archive import entry point (the
existing archive upload flow) as a Data section alongside export.

#### Scenario: Start an import
- **WHEN** the user opens Account → Data and uploads a supported archive
- **THEN** the import flow runs (upload, parse, results) as it does today from
  its current entry point

### Requirement: Data export UI
The Account screen SHALL offer a "download your data" action that retrieves the
user's data export — a ZIP of per-table JSON files produced by the existing
export service — and delivers it as a file download.

#### Scenario: Export data
- **WHEN** the user triggers the export action
- **THEN** a ZIP file downloads containing the exported account data

#### Scenario: Export failure
- **WHEN** the export request fails
- **THEN** the UI shows an error and the action can be retried

### Requirement: Account deletion surface
The Account screen SHALL provide account deletion with two modes — delete
immediately, or schedule deletion with a 30-day restore window — behind a
confirmation that requires typing the account's username. The deletion behavior
itself (data purge, federated retraction, soft-delete restore) is defined by
the `account-lifecycle` spec; this requirement covers its user-facing surface.

#### Scenario: Confirm and delete immediately
- **WHEN** the user types their username exactly and confirms immediate
  deletion
- **THEN** the account is deleted per `account-lifecycle` and the session ends

#### Scenario: Schedule deletion
- **WHEN** the user confirms deletion with the 30-day option
- **THEN** the account is scheduled for deletion and can be restored by
  logging back in within the window

#### Scenario: Confirmation gate
- **WHEN** the typed confirmation does not match the username
- **THEN** the delete action stays disabled

### Requirement: RSS panel is not on Account
The RSS subscription panel SHALL NOT appear on the Account screen (RSS is
dropped from the product for now).

#### Scenario: No RSS panel
- **WHEN** the user views the Account screen
- **THEN** no RSS subscription management UI is present
