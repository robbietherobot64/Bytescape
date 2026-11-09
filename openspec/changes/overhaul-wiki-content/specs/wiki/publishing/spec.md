# Spec Delta

## MODIFIED Requirements

### Requirement: Only intended content is published
The publish set SHALL be the files under `wiki/` except editor/scratch files
(dotfiles, editor swap files), except the denylisted paths, plus the four
referenced root documents. The denylist SHALL cover `wiki/product/code-audit.md`
(live vulnerability inventory), `wiki/product/prd.md` (archived reference
superseded by VISION and mvp-scope), and everything under `wiki/design/`
(internal working specs). Denylisted content SHALL NOT be published or listed in
navigation.

#### Scenario: Audit page is not served
- **WHEN** the published site is requested at `/wiki/product/code-audit.md`
- **THEN** the audit content is not served; the request falls back to the wiki
  entry page

#### Scenario: Archived PRD is not served
- **WHEN** the published site is requested at `/wiki/product/prd.md`
- **THEN** the PRD content is not served; the request falls back to the wiki
  entry page

#### Scenario: Design specs are not served
- **WHEN** the published site is requested at `/wiki/design/screens/feed.md`
- **THEN** the screen spec content is not served; the request falls back to the
  wiki entry page

#### Scenario: No scratch files on the published site
- **WHEN** the published tree is inspected on the server
- **THEN** no dotfile or editor swap file is present

#### Scenario: Audit page absent from navigation
- **WHEN** navigation is rendered
- **THEN** no entry for `code-audit`, `product/prd`, or any design screen spec
  appears

#### Scenario: Build fails if an excluded file is staged
- **WHEN** a denylisted file is present in the staging tree at build time
- **THEN** the build fails with an error naming the file

### Requirement: Navigation lists every published page
The build SHALL generate the navigation manifest from the publish tree, and the
wiki page SHALL render sidebar entries from that manifest, grouped by the
page's directory, so every published page is reachable from the sidebar.
Sections SHALL appear in a preferred reading order — Home, Users, Developers,
Docs, Architecture, Product — with any section not in that list sorted after,
alphabetically.

#### Scenario: Sidebar covers all published pages
- **WHEN** a visitor loads the wiki
- **THEN** the sidebar lists every published page with its title, grouped by
  section derived from the page's directory

#### Scenario: Sections appear in reading order
- **WHEN** navigation is rendered
- **THEN** the Home section is first, followed by Users, Developers, Docs,
  Architecture, and Product, in that order

#### Scenario: New page appears without code changes
- **WHEN** a new markdown page is added under `wiki/` and republished
- **THEN** it appears in the sidebar with no edit to `index.html`

#### Scenario: Manifest failure is visible
- **WHEN** the navigation manifest cannot be loaded
- **THEN** the sidebar shows a visible error state rather than an empty or
  stale navigation

### Requirement: Pages are addressable by shareable URL
The wiki SHALL reflect the current page in the URL fragment so that copying the
address bar reopens the same page, and browser back/forward SHALL follow wiki
navigation.

#### Scenario: Direct open of a deep link
- **WHEN** a visitor opens `/wiki/#/users/overview`
- **THEN** that page renders, not the home page

#### Scenario: Shared URL opens the same page
- **WHEN** a visitor shares the URL of a non-home page and it is opened
- **THEN** the same page renders for the recipient

#### Scenario: History navigation
- **WHEN** the browser back or forward buttons are used
- **THEN** the wiki navigates to the previous or next page in history
