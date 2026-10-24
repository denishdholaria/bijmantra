"""
Authentication endpoints
Login, register, token management
"""

import secrets
from datetime import UTC, datetime, timedelta

from fastapi import APIRouter, Depends, Header, HTTPException, Request, Response, status
from fastapi.security import OAuth2PasswordRequestForm
from pydantic import BaseModel
from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncSession

from brain.shared import get_current_user
from app.core.config import settings
from brain.shared import get_db
from app.core.password_validation import is_strong_password
from app.core.security import (
    create_access_token,
    create_refresh_token,
    decode_access_token,
    decode_refresh_token,
    get_client_ip,
    is_token_revoked,
    revoke_token_id,
)
from app.crud.core import user as user_crud
from app.models.core import Organization
from app.models.core import User as UserModel
from app.modules.core.services.rate_limiter_service import RateLimitType, rate_limiter
from app.schemas.core import User, UserCreate


router = APIRouter()


class Token(BaseModel):
    """Token response with user and organization info"""

    access_token: str
    token_type: str = "bearer"
    user: dict | None = None


class TokenData(BaseModel):
    """Token data"""

    user_id: int | None = None


_FAILED_LOGIN_ATTEMPTS: dict[str, dict] = {}
_PASSWORD_ROTATION_DAYS = 90


def _is_production_environment() -> bool:
    return settings.ENVIRONMENT.lower() in {"prod", "production"}


def _local_password_login_allowed() -> bool:
    return (
        not _is_production_environment()
        or settings.ALLOW_LOCAL_PASSWORD_LOGIN_IN_PRODUCTION
    )


def _assert_local_password_login_allowed() -> None:
    if _local_password_login_allowed():
        return

    raise HTTPException(
        status_code=status.HTTP_403_FORBIDDEN,
        detail=(
            "Local password login is disabled in production. "
            "Use the configured identity provider."
        ),
    )


def _login_key(email: str) -> str:
    return email.strip().lower()


def _is_locked(email: str) -> bool:
    record = _FAILED_LOGIN_ATTEMPTS.get(_login_key(email))
    if not record:
        return False
    until = record.get("locked_until")
    return bool(until and datetime.now(UTC) < until)


def _record_failed_login(email: str) -> None:
    rec = _FAILED_LOGIN_ATTEMPTS.setdefault(_login_key(email), {"count": 0, "locked_until": None})
    rec["count"] += 1
    if rec["count"] >= 5:
        rec["locked_until"] = datetime.now(UTC) + timedelta(minutes=15)


def _clear_failed_login(email: str) -> None:
    _FAILED_LOGIN_ATTEMPTS.pop(_login_key(email), None)


@router.post("/login", response_model=Token)
async def login(
    request: Request,
    response: Response,
    db: AsyncSession = Depends(get_db),
    form_data: OAuth2PasswordRequestForm = Depends(),
):
    """
    OAuth2 compatible token login.

    Rate limited: 5 attempts per 15 minutes per IP.

    Returns token along with user and organization info so frontend can:
    1. Determine if user is in Demo Organization
    2. Set appropriate UI state
    3. Filter data accordingly
    """
    _assert_local_password_login_allowed()

    # Rate limit check (M2 fix)
    client_ip = get_client_ip(request)
    rate_check = await rate_limiter.check(RateLimitType.LOGIN, client_ip)

    if not rate_check.allowed:
        raise HTTPException(
            status_code=status.HTTP_429_TOO_MANY_REQUESTS,
            detail=f"Too many login attempts. Try again in {rate_check.retry_after} seconds.",
            headers={
                "Retry-After": str(rate_check.retry_after),
                "X-RateLimit-Limit": "5",
                "X-RateLimit-Remaining": "0",
                "X-RateLimit-Reset": rate_check.reset_at.isoformat(),
            },
        )

    email = _login_key(form_data.username)

    if _is_locked(email):
        raise HTTPException(
            status_code=423, detail="Account temporarily locked due to failed login attempts"
        )

    user = await user_crud.authenticate(db, email=email, password=form_data.password)

    if not user:
        _record_failed_login(email)
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Incorrect email or password",
            headers={
                "WWW-Authenticate": "Bearer",
                "X-RateLimit-Remaining": str(rate_check.remaining),
            },
        )

    _clear_failed_login(email)

    if not user.is_active:
        raise HTTPException(status_code=status.HTTP_400_BAD_REQUEST, detail="Inactive user")

    # Fetch organization info
    org_result = await db.execute(
        select(Organization).where(Organization.id == user.organization_id)
    )
    organization = org_result.scalar_one_or_none()

    session_expires_at = datetime.now(UTC) + timedelta(minutes=settings.REFRESH_TOKEN_EXPIRE_MINUTES)
    token_data = {
        "sub": str(user.id),
        "organization_id": user.organization_id,
        "is_superuser": user.is_superuser,
        "session_exp": int(session_expires_at.timestamp()),
    }
    access_token_expires = timedelta(minutes=settings.ACCESS_TOKEN_EXPIRE_MINUTES)
    access_token = create_access_token(
        data=token_data,
        expires_delta=access_token_expires,
    )
    refresh_token = create_refresh_token(
        data=token_data,
        expires_delta=timedelta(minutes=settings.REFRESH_TOKEN_EXPIRE_MINUTES),
    )

    # Pilot session cookie: same-origin browsers send this automatically on
    # cell-API calls, letting the edge proxy verify the session without any
    # client-readable identity. Cookies are ignored over plain HTTP by the
    # browser when Secure is set; JSON token behavior is unchanged for dev.
    cookie_secure = _is_production_environment() or request.url.scheme == "https"
    response.set_cookie(
        key="bijmantra_session",
        value=access_token,
        max_age=settings.ACCESS_TOKEN_EXPIRE_MINUTES * 60,
        path="/",
        secure=cookie_secure,
        httponly=True,
        samesite="lax",
    )
    response.set_cookie(
        key="bijmantra_refresh",
        value=refresh_token,
        max_age=settings.REFRESH_TOKEN_EXPIRE_MINUTES * 60,
        path="/api/auth",
        secure=cookie_secure,
        httponly=True,
        samesite="lax",
    )

    # Determine if this is a demo user
    is_demo = user.email == settings.DEMO_USER_EMAIL or (
        organization and organization.name == settings.DEMO_ORG_NAME
    )

    # Get user roles
    user_roles = []
    user_permissions = []
    if user.is_superuser:
        user_roles = ["superuser"]
        # Superusers have all permissions - import from permissions module
        from app.core.permissions import Permission

        user_permissions = [p.value for p in Permission]
    else:
        # Get roles from user_roles relationship
        user_roles = user.roles if hasattr(user, "roles") else []
        user_permissions = user.permissions if hasattr(user, "permissions") else []

    return {
        "access_token": access_token,
        "token_type": "bearer",
        "user": {
            "id": user.id,
            "email": user.email,
            "full_name": user.full_name,
            "organization_id": user.organization_id,
            "organization_name": organization.name if organization else None,
            "is_demo": is_demo,
            "is_superuser": user.is_superuser,
            "is_active": user.is_active,
            "roles": user_roles,
            "permissions": user_permissions,
        },
    }


@router.post("/refresh", response_model=Token)
async def refresh_session(
    request: Request,
    response: Response,
    db: AsyncSession = Depends(get_db),
):
    refresh_token = request.cookies.get("bijmantra_refresh")
    payload = decode_refresh_token(refresh_token) if refresh_token else None
    session_exp = payload.get("session_exp") if payload else None
    user_id = payload.get("sub") if payload else None
    now = datetime.now(UTC)

    if (
        not payload
        or is_token_revoked(payload.get("jti"))
        or not isinstance(session_exp, (int, float))
        or session_exp <= now.timestamp()
        or not isinstance(user_id, str)
        or not user_id.isdigit()
    ):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Refresh session expired",
            headers={"WWW-Authenticate": "Bearer"},
        )

    result = await db.execute(select(UserModel).where(UserModel.id == int(user_id)))
    user = result.scalar_one_or_none()
    if not user or not user.is_active or user.organization_id != payload.get("organization_id"):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Refresh session expired",
            headers={"WWW-Authenticate": "Bearer"},
        )

    remaining_session = timedelta(seconds=session_exp - now.timestamp())
    access_expires = min(
        timedelta(minutes=settings.ACCESS_TOKEN_EXPIRE_MINUTES),
        remaining_session,
    )
    access_token = create_access_token(
        data={
            "sub": str(user.id),
            "organization_id": user.organization_id,
            "is_superuser": user.is_superuser,
            "session_exp": int(session_exp),
        },
        expires_delta=access_expires,
    )
    cookie_secure = _is_production_environment() or request.url.scheme == "https"
    response.set_cookie(
        key="bijmantra_session",
        value=access_token,
        max_age=max(1, int(access_expires.total_seconds())),
        path="/",
        secure=cookie_secure,
        httponly=True,
        samesite="lax",
    )
    return {"access_token": access_token, "token_type": "bearer"}


@router.post("/register", response_model=User, status_code=status.HTTP_201_CREATED)
async def register(user_in: UserCreate, db: AsyncSession = Depends(get_db)):
    """
    Register a new user
    """
    # Check if user already exists
    existing_user = await user_crud.get_by_email(db, email=user_in.email)
    if existing_user:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST, detail="Email already registered"
        )

    if not is_strong_password(user_in.password):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Password policy violation: must be at least 8 characters and contain an uppercase letter, a lowercase letter, a digit, and a special character.",
        )

    # Create user
    user = await user_crud.create(db, obj_in=user_in)
    await db.commit()

    return user


@router.get("/me", response_model=User)
async def get_me(current_user: UserModel = Depends(get_current_user)):
    """
    Get current authenticated user
    """
    return current_user


@router.post("/logout")
async def logout(
    request: Request,
    response: Response,
):
    """
    Invalidate the current session: revoke the presented token server-side
    and clear the session cookie. Requires a valid session.
    """
    from app.api.deps import extract_session_token

    token = extract_session_token(request)
    payload = decode_access_token(token) if token else None
    revoke_token_id(payload.get("jti") if payload else None)
    refresh_token = request.cookies.get("bijmantra_refresh")
    refresh_payload = decode_refresh_token(refresh_token) if refresh_token else None
    revoke_token_id(refresh_payload.get("jti") if refresh_payload else None)
    cookie_secure = _is_production_environment() or request.url.scheme == "https"
    response.delete_cookie(key="bijmantra_session", path="/", secure=cookie_secure)
    response.delete_cookie(
        key="bijmantra_refresh",
        path="/api/auth",
        secure=cookie_secure,
        httponly=True,
        samesite="lax",
    )
    return {"status": "ok"}


@router.post("/reset-rate-limit")
async def reset_rate_limit(
    request: Request,
    target_ip: str | None = None,
    x_ratelimit_reset_token: str | None = Header(None, alias="X-RateLimit-Reset-Token"),
):
    """
    Reset rate limit for the requesting IP or a specific IP.

    SECURITY: Only available in development/test mode (DEBUG=True) AND requires a valid token.
    This endpoint is used by E2E tests to reset rate limits between test runs.

    Args:
        target_ip: Optional IP to reset. If not provided, resets for requesting IP.
    """
    if not settings.DEBUG:
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail="Rate limit reset is only available in development mode",
        )

    # Verify reset token
    if (
        not settings.RATE_LIMIT_RESET_TOKEN
        or x_ratelimit_reset_token != settings.RATE_LIMIT_RESET_TOKEN
    ):
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail="Invalid or missing rate limit reset token",
        )

    client_ip = get_client_ip(request)
    ip_to_reset = target_ip if target_ip else client_ip

    await rate_limiter.reset(RateLimitType.LOGIN, ip_to_reset)
    _FAILED_LOGIN_ATTEMPTS.clear()

    return {
        "status": "ok",
        "message": f"Rate limit reset for {ip_to_reset}",
        "ip": ip_to_reset,
        "requested_by": client_ip,
    }


@router.post("/reset-all-rate-limits")
async def reset_all_rate_limits(
    request: Request,
    x_ratelimit_reset_token: str | None = Header(None, alias="X-RateLimit-Reset-Token"),
):
    """
    Reset ALL rate limits (clears the entire in-memory store).

    SECURITY: Only available in development/test mode (DEBUG=True) AND requires a valid token.
    Use with caution - this clears rate limits for all users.
    """
    if not settings.DEBUG:
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail="Rate limit reset is only available in development mode",
        )

    # Verify reset token
    if (
        not settings.RATE_LIMIT_RESET_TOKEN
        or x_ratelimit_reset_token != settings.RATE_LIMIT_RESET_TOKEN
    ):
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail="Invalid or missing rate limit reset token",
        )

    # Clear all in-memory rate limit data
    rate_limiter._in_memory_store.clear()
    rate_limiter._blocked.clear()
    _FAILED_LOGIN_ATTEMPTS.clear()

    client_ip = get_client_ip(request)

    return {
        "status": "ok",
        "message": "All rate limits cleared",
        "requested_by": client_ip,
    }


@router.post("/2fa/otp")
async def generate_otp_stub(current_user: UserModel = Depends(get_current_user)):
    """2FA support stub: returns OTP challenge metadata."""
    otp = secrets.token_hex(3).upper()
    return {"challenge": "otp", "otp_preview": otp[:2] + "****", "ttl_seconds": 300}
