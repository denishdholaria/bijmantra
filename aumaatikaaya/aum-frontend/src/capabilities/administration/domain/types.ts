/**
 * Administration domain — users, teams, system invariants.
 * Ownership: capabilities/administration/domain
 */

export interface User {
  id: string;
  email: string;
  name: string;
  role: string;
  organization_id: string;
}

export interface Team {
  id: string;
  name: string;
  members: User[];
}

export interface Profile {
  user_id: string;
  display_name: string;
  bio?: string;
}

export interface SystemSettings {
  key: string;
  value: string;
  category: string;
}
