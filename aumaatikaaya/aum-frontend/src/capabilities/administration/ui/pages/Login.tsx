/**
 * Login Page - Thin Adapter
 * 
 * Thin route-entry adapter for the Login feature.
 * All business logic lives in features/auth/LoginForm.tsx
 */

import { LoginForm } from '@/platform/auth/features/LoginForm'

export function Login() {
  return <LoginForm />
}
