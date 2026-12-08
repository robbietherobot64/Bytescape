# Bytescape — Component Inventory

**Date:** 2026-05-28

## Overview

The frontend contains ~40 React components organized into screens, layout components, and a profile widget system with 12 widget types.

## Screens (9)

| Screen | File | Description |
|--------|------|-------------|
| LoginFlow | `screens/LoginFlow.tsx` | 12-phase login wizard (welcome → auth → terminal boot → feed) |
| LoginScreen | `screens/LoginScreen.tsx` | Legacy login (preserved for fallback) |
| AccountSetup | `screens/AccountSetup.tsx` | Initial profile setup for new users |
| FeedScreen | `screens/FeedScreen.tsx` | Feed wrapper that renders FeedLayout |
| ProfileScreen | `screens/ProfileScreen.tsx` | Profile page with widget grid (own or viewed user) |
| AccountsScreen | `screens/AccountsScreen.tsx` | Account management + RSS + import |
| ChatScreen | `screens/ChatScreen.tsx` | Full-screen chat with conversation sidebar |
| EventsScreen | `screens/EventsScreen.tsx` | Events (dead code — EventsLayout used instead) |
| Placeholder | `screens/Placeholder.tsx` | Future tab placeholder |
| ForumsScreen | `screens/ForumsScreen.tsx` | 3-column forum layout (topics list, thread, sidebar) |
| ExchangeScreen | `screens/ExchangeScreen.tsx` | 3-column marketplace layout (listings, detail, messages) |
| VaultScreen | `screens/VaultScreen.tsx` | Media gallery grid with upload form and lightbox |

## Tab Navigation

| Component | File | Description |
|-----------|------|-------------|
| TabBar | `components/TabBar.tsx` | Browser-style tabs with close, hamburger menu for hidden tabs |

## Feed System (3-column layout)

| Component | File | Description |
|-----------|------|-------------|
| FeedLayout | `components/FeedLayout.tsx` | 3-column orchestrator (sidebar 280px / center 1fr / social 300px) |
| FeedColumn | `components/FeedColumn.tsx` | Center column: post list, interest picker, pagination |
| CategorySidebar | `components/CategorySidebar.tsx` | Left sidebar: search, categorized posts, subscriptions |
| SocialPanel | `components/SocialPanel.tsx` | Right panel: friends list, inline chat mini |
| PostCard | `components/PostCard.tsx` | Post rendering: reactions, embeds, lightbox, comments, thread expansion |
| ComposerModal | `components/ComposerModal.tsx` | Post creation modal with content, visibility, cross-posting, media |

## Events System (3-column layout)

| Component | File | Description |
|-----------|------|-------------|
| EventsLayout | `components/EventsLayout.tsx` | 3-column events orchestrator |
| EventsColumn | `components/EventsColumn.tsx` | Event cards grid + create event form |
| EventsSidebar | `components/EventsSidebar.tsx` | Filter controls (status, date, location, search) |
| EventsRightPanel | `components/EventsRightPanel.tsx` | RSVP list for selected event |

## Profile Widget System

### Layout Components

| Component | File | Description |
|-----------|------|-------------|
| ProfileGrid | `components/profile/ProfileGrid.tsx` | react-grid-layout wrapper (20 cols, 10px row height, no compact, no collision) |
| ProfileToolbar | `components/profile/ProfileToolbar.tsx` | Edit/Preview/Save/Cancel with widget tray for adding |
| WidgetThemeEditor | `components/profile/WidgetThemeEditor.tsx` | Per-widget editor (background, border, text color, font, padding, shadow, border radius) |
| ProfileHeader | `components/profile/ProfileHeader.tsx` | Avatar, banner, display name, pronouns, location |
| ProfileLayout | `components/profile/ProfileLayout.tsx` | Profile page orchestrator |
| ProfileTabs | `components/profile/ProfileTabs.tsx` | Wall/Posts tab switcher |
| ProfileDetails | `components/profile/ProfileDetails.tsx` | Bio, location, website, interests chips, social links |
| ProfileEditForm | `components/profile/ProfileEditForm.tsx` | Profile editing form (all fields) |
| ProfileWall | `components/profile/ProfileWall.tsx` | Guestbook with alternating row colors |
| ProfilePosts | `components/profile/ProfilePosts.tsx` | Paginated profile feed |
| ProfileSidebarLeft | `components/profile/ProfileSidebarLeft.tsx` | Friends list with search |
| ProfileSidebarRight | `components/profile/ProfileSidebarRight.tsx` | Following list with search |

### Widget Types (12)

| Widget | File | Description |
|--------|------|-------------|
| Banner | `widgets/WidgetBanner.tsx` | Full-width banner image |
| AvatarName | `widgets/WidgetAvatarName.tsx` | Avatar + display name |
| About | `widgets/WidgetAbout.tsx` | Bio, location, website, interests |
| Stats | `widgets/WidgetStats.tsx` | Post/following/follower counts |
| Posts | `widgets/WidgetPosts.tsx` | Recent posts list |
| Friends | `widgets/WidgetFriends.tsx` | Friends list widget |
| Following | `widgets/WidgetFollowing.tsx` | Following list widget |
| Wall | `widgets/WidgetWall.tsx` | Guestbook widget |
| MusicPlayer | `widgets/WidgetMusicPlayer.tsx` | Music player with playlist |
| PhotoGallery | `widgets/WidgetPhotoGallery.tsx` | Photo grid gallery |
| CustomLinks | `widgets/WidgetCustomLinks.tsx` | Custom link buttons |
| Navigation | `widgets/WidgetNavigation.tsx` | Site navigation links |
| ProfileHeader | `widgets/WidgetProfileHeader.tsx` | Combined header widget |
| Status | `widgets/WidgetStatus.tsx` | Status/mood message |

### Support Files

| File | Description |
|------|-------------|
| `widgetTypes.ts` | Widget type enum, defaults, layout presets |

## Other Components

| Component | File | Description |
|-----------|------|-------------|
| TerminalBoot | `components/TerminalBoot.tsx` | Terminal boot animation sequence |
| TerminalMenu | `components/TerminalMenu.tsx` | Keyboard-navigable menu (↑↓, Enter) |
| OAuthCallback | `components/OAuthCallback.tsx` | URL param detection for OAuth success/failure |

## Entry Points

| File | Description |
|------|-------------|
| `main.tsx` | ReactDOM.createRoot + global error handler |
| `App.tsx` | Root component: phase/tab state machine, error boundary, event listeners |

## Utility Modules

| File | Description |
|------|-------------|
| `utils/api.ts` | Core API client (fetch wrapper, JWT auth, 575 lines, all type definitions + API functions) |
| `utils/apiChat.ts` | Chat-specific API endpoints |
| `utils/matrix.ts` | matrix-js-sdk initialization, room management, message handling |
| `utils/interests.ts` | 55 interests across 10 categories with platform source mappings |
| `utils/crypto.ts` | Ed25519 key generation via Web Crypto API |
