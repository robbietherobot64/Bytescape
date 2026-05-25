import type { ReactNode } from 'react';

interface ProfileLayoutProps {
  theme: string;
  left: ReactNode;
  center: ReactNode;
  right: ReactNode;
}

export default function ProfileLayout({ theme, left, center, right }: ProfileLayoutProps) {
  return (
    <div className={`profile-layout theme-${theme}`}>
      <aside className="profile-sidebar-left">{left}</aside>
      <main className="profile-center">{center}</main>
      <aside className="profile-sidebar-right">{right}</aside>
    </div>
  );
}
