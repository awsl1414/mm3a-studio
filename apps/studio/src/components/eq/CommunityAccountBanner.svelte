<script lang="ts">
import {
  AlertCircle,
  ExternalLink,
  Eye,
  EyeOff,
  LogOut,
  Mail,
  Send,
  Sparkles,
  Star,
  UserCheck,
  UserPlus,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { COMMUNITY_REGIONS, COMMUNITY_REGISTER_LIMITS } from '../../lib/constants';
import { formatCommandError } from '../../lib/i18n';
import { deviceStore, i18nStore, themeStore } from '../../lib/stores';
import type { CommunityRegion } from '../../lib/types';
import { isMainlandCnPhone, isValidCommunityEmail } from '../../lib/validation';
import { AppModal, LiquidGlassSegment, StatusBanner } from '../ui';
import DefaultAvatar from './DefaultAvatar.svelte';

const AUTH_REGION_ITEMS = COMMUNITY_REGIONS.map((region) => ({ id: region }));
const AUTH_TAB_ITEMS: ReadonlyArray<{ id: 'login' | 'register' }> = [
  { id: 'login' },
  { id: 'register' },
];

interface Props {
  authModalOpen: boolean;
  onAuthModalChange: (open: boolean) => void;
  onOpenPublish: () => void;
}

let { authModalOpen, onAuthModalChange, onOpenPublish }: Props = $props();

let authTab = $state<'login' | 'register'>('login');
let loginRegion = $state<CommunityRegion>(themeStore.communityDefaultRegion);
let loginAccount = $state('');
let loginSecret = $state('');
let showLoginPassword = $state(false);

let registerUsername = $state('');
let registerEmail = $state('');
let registerCode = $state('');
let registerPassword = $state('');
let registerConfirmPassword = $state('');
let showRegisterPassword = $state(false);
let emailCodeSending = $state(false);
let emailCodeCooldown = $state(0);
let emailCodeSentTo = $state<string | null>(null);
let emailCodeTimer: ReturnType<typeof setInterval> | null = null;
let actionPending = $state(false);

let m = $derived(i18nStore.m);
let session = $derived(deviceStore.communitySession);
let busy = $derived(deviceStore.communityLoading || actionPending);

let displayName = $derived(session.nickname ?? session.username ?? session.accountHint ?? 'MM3A');
let handleText = $derived(
  session.username ? `@${session.username}` : session.email ? session.email : session.accountHint,
);
let publishedCount = $derived(session.publishedCount ?? 0);
let favoritesCount = $derived(session.favoritesCount ?? deviceStore.localFavoriteIds.length);

let authErrorReason = $derived(
  typeof deviceStore.communityAuthError?.details?.reason === 'string'
    ? deviceStore.communityAuthError.details.reason
    : null,
);
let formattedAuthError = $derived(
  deviceStore.communityAuthError
    ? formatCommandError(deviceStore.communityAuthError, m, i18nStore.locale)
    : null,
);

let registerUsernameLen = $derived([...registerUsername.trim()].length);
let isRegisterUsernameValid = $derived(
  registerUsernameLen >= COMMUNITY_REGISTER_LIMITS.USERNAME_MIN &&
    registerUsernameLen <= COMMUNITY_REGISTER_LIMITS.USERNAME_MAX,
);
let registerUsernameError = $derived(
  registerUsername.trim().length > 0 && !isRegisterUsernameValid
    ? m.eq.community.register.usernameLengthError(
        COMMUNITY_REGISTER_LIMITS.USERNAME_MIN,
        COMMUNITY_REGISTER_LIMITS.USERNAME_MAX,
      )
    : null,
);

let isRegisterEmailValid = $derived(isValidCommunityEmail(registerEmail));
let registerEmailError = $derived(
  registerEmail.trim().length > 0 && !isRegisterEmailValid
    ? m.eq.community.register.emailInvalidError
    : null,
);

let registerPasswordLen = $derived([...registerPassword].length);
let isRegisterPasswordValid = $derived(
  registerPasswordLen >= COMMUNITY_REGISTER_LIMITS.PASSWORD_MIN &&
    registerPasswordLen <= COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX,
);
let registerPasswordError = $derived(
  registerPassword.length > 0 && !isRegisterPasswordValid
    ? m.eq.community.register.passwordLengthError(
        COMMUNITY_REGISTER_LIMITS.PASSWORD_MIN,
        COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX,
      )
    : null,
);

let isRegisterConfirmValid = $derived(
  registerConfirmPassword.length > 0 && registerConfirmPassword === registerPassword,
);
let registerConfirmError = $derived(
  registerConfirmPassword.length > 0 && registerConfirmPassword !== registerPassword
    ? m.eq.community.register.confirmPasswordMismatchError
    : null,
);

let canSubmitRegister = $derived(
  isRegisterUsernameValid &&
    isRegisterEmailValid &&
    registerCode.trim().length > 0 &&
    isRegisterPasswordValid &&
    isRegisterConfirmValid,
);

function stopEmailCodeTimer(): void {
  if (emailCodeTimer) {
    clearInterval(emailCodeTimer);
    emailCodeTimer = null;
  }
}

function clearSecrets(): void {
  loginSecret = '';
  registerPassword = '';
  registerConfirmPassword = '';
  registerCode = '';
  showLoginPassword = false;
  showRegisterPassword = false;
}

onMount(() => {
  return () => {
    stopEmailCodeTimer();
    clearSecrets();
  };
});

function handleModalOpenChange(nextOpen: boolean): void {
  if (!nextOpen) {
    deviceStore.clearCommunityAuthError();
    clearSecrets();
  }
  onAuthModalChange(nextOpen);
}

function clearAuthFeedback(): void {
  deviceStore.clearCommunityAuthError();
}

function switchAuthTab(tab: 'login' | 'register'): void {
  if (authTab === tab) return;
  authTab = tab;
  clearAuthFeedback();
}

function selectLoginRegion(region: CommunityRegion): void {
  if (loginRegion === region) return;
  loginRegion = region;
  clearAuthFeedback();
}

function openRegisterFromLogin(): void {
  const trimmed = loginAccount.trim();
  if (isValidCommunityEmail(trimmed) && !registerEmail.trim()) {
    registerEmail = trimmed;
  } else if (trimmed.length > 0 && !isMainlandCnPhone(trimmed) && !registerUsername.trim()) {
    registerUsername = trimmed;
  }
  switchAuthTab('register');
}

function openLoginFromRegister(): void {
  const trimmedEmail = registerEmail.trim();
  if (isValidCommunityEmail(trimmedEmail)) {
    loginAccount = trimmedEmail;
  }
  switchAuthTab('login');
}

async function handleLogin(): Promise<void> {
  if (busy || !loginAccount.trim() || !loginSecret.trim()) return;
  actionPending = true;
  const secretToSend = loginSecret;
  // 立即清空本地响应式密码状态，避免敏感凭据驻留内存
  loginSecret = '';
  try {
    const ok = await deviceStore.loginCommunity({
      region: loginRegion,
      authMode: 'password',
      account: loginAccount.trim(),
      secret: secretToSend,
    });
    if (ok) {
      showLoginPassword = false;
      onAuthModalChange(false);
      await deviceStore.refreshCommunityAll();
    }
  } finally {
    actionPending = false;
  }
}

async function handleSendEmailCode(): Promise<void> {
  if (busy || emailCodeSending || emailCodeCooldown > 0 || !isRegisterEmailValid) return;
  const targetEmail = registerEmail.trim();
  emailCodeSending = true;
  emailCodeSentTo = null;
  try {
    const ok = await deviceStore.sendCommunityEmailCode(loginRegion, targetEmail);
    if (ok) {
      emailCodeSentTo = targetEmail;
      emailCodeCooldown = COMMUNITY_REGISTER_LIMITS.EMAIL_CODE_COOLDOWN_SEC;
      stopEmailCodeTimer();
      emailCodeTimer = setInterval(() => {
        if (emailCodeCooldown <= 1) {
          emailCodeCooldown = 0;
          stopEmailCodeTimer();
        } else {
          emailCodeCooldown -= 1;
        }
      }, 1_000);
    }
  } finally {
    emailCodeSending = false;
  }
}

async function handleRegister(): Promise<void> {
  if (busy || !canSubmitRegister) return;
  actionPending = true;
  const emailSnapshot = registerEmail.trim();
  const payload = {
    region: loginRegion,
    username: registerUsername.trim(),
    email: emailSnapshot,
    password: registerPassword,
    code: registerCode.trim(),
  };
  try {
    const created = await deviceStore.registerCommunity(payload);
    if (created) {
      clearSecrets();
      registerUsername = '';
      registerEmail = '';
      emailCodeSentTo = null;
      emailCodeCooldown = 0;
      stopEmailCodeTimer();
      loginAccount = emailSnapshot;
      authTab = 'login';
    }
  } finally {
    actionPending = false;
  }
}

async function handleLogout(): Promise<void> {
  if (busy) return;
  actionPending = true;
  try {
    await deviceStore.logoutCommunity();
  } finally {
    actionPending = false;
  }
}

async function handleOpenCommunityWeb(): Promise<void> {
  await deviceStore.openCommunityWeb(loginRegion);
}
</script>

<div
  data-testid="community-account-banner"
  class="relative overflow-hidden rounded-2xl border border-studio-border bg-studio-surface/92 p-4"
>
  <!-- 柔和主题光晕角标 -->
  <div
    class="pointer-events-none absolute -top-12 -right-12 h-36 w-36 rounded-full opacity-18 blur-2xl"
    style="background: radial-gradient(circle, var(--color-accent-cyan), transparent 70%);"
    aria-hidden="true"
  ></div>

  {#if session.signedIn}
    <div class="relative flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
      <div class="flex min-w-0 items-center gap-3.5">
        <DefaultAvatar
          src={session.avatarDataUrl}
          name={displayName}
          size={54}
          ring
        />

        <div class="min-w-0 space-y-1">
          <div class="flex flex-wrap items-center gap-2">
            <h3 class="truncate text-sm font-bold text-studio-ink">{displayName}</h3>
            {#if handleText && handleText !== displayName}
              <span class="truncate font-mono text-[11px] text-studio-subtle">{handleText}</span>
            {/if}
            <span
              class="inline-flex shrink-0 items-center rounded-md border border-accent-emerald/45 bg-accent-emerald/12 px-2 py-0.5 text-[10px] font-medium text-accent-emerald"
            >
              {m.eq.community.regions[session.region]}
            </span>
          </div>

          <p class="line-clamp-1 text-xs text-studio-muted">
            {session.bio?.trim() || m.eq.community.accountProfileBioEmpty}
          </p>

          <div class="flex flex-wrap items-center gap-2 pt-0.5">
            <span
              class="inline-flex items-center gap-1 rounded-md border border-studio-border-soft bg-studio-bg/80 px-2 py-0.5 font-mono text-[10.5px] text-studio-muted tabular-nums"
            >
              <Sparkles class="h-3 w-3 text-accent-cyan" />
              {m.eq.community.accountStatPublished(publishedCount)}
            </span>
            <span
              class="inline-flex items-center gap-1 rounded-md border border-studio-border-soft bg-studio-bg/80 px-2 py-0.5 font-mono text-[10.5px] text-studio-muted tabular-nums"
            >
              <Star class="h-3 w-3 text-accent-amber" />
              {m.eq.community.accountStatFavorites(favoritesCount)}
            </span>
          </div>
        </div>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={busy}
          onclick={onOpenPublish}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-xl border border-transparent bg-accent-cyan px-3.5 py-2 text-xs font-semibold text-studio-on-accent shadow-sm transition-opacity hover:opacity-92"
        >
          <Send class="h-3.5 w-3.5" />
          <span>{m.eq.community.publishToggleButton}</span>
        </button>

        <button
          type="button"
          disabled={busy}
          onclick={() => void handleLogout()}
          class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs font-medium text-studio-muted transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
        >
          <LogOut class="h-3.5 w-3.5" />
          <span>{m.eq.community.signOutButton}</span>
        </button>
      </div>
    </div>
  {:else}
    <div class="relative flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
      <div class="flex min-w-0 items-center gap-3.5">
        <DefaultAvatar name="MOONDROP Lab" size={48} />
        <div class="min-w-0 space-y-0.5">
          <h3 class="truncate text-sm font-semibold text-studio-ink">
            {m.eq.community.accountGuestTitle}
          </h3>
          <p class="text-xs leading-relaxed text-studio-muted">
            {m.eq.community.accountGuestHint}
          </p>
        </div>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={busy}
          onclick={() => {
            authTab = 'login';
            onAuthModalChange(true);
          }}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-xl border border-transparent bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent shadow-sm transition-opacity hover:opacity-92"
        >
          <UserCheck class="h-3.5 w-3.5" />
          <span>{m.eq.community.signInButton}</span>
        </button>
      </div>
    </div>
  {/if}
</div>

<!-- 社区登录与注册弹窗 -->
<AppModal
  open={authModalOpen && !session.signedIn}
  onOpenChange={handleModalOpenChange}
  title={m.eq.community.modalTitleAuth}
  maxWidth="md"
>
  {#snippet icon()}
    <UserCheck class="h-4 w-4 text-accent-amber" />
  {/snippet}

  <div class="space-y-3">
    <!-- 服务区域 + 登录/注册切换 -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <LiquidGlassSegment
        items={AUTH_REGION_ITEMS}
        value={loginRegion}
        layout="wrap"
        role="radiogroup"
        ariaLabel={m.settings.communityRegion.title}
        slotName="community-auth-regions"
        accent="amber"
        disabled={busy}
        trackClass="rounded-lg p-0.5"
        itemClass="flex items-center justify-center rounded-md px-2 py-1 text-[10.5px] font-medium"
        onChange={(region) => selectLoginRegion(region)}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={busy
              ? 'text-studio-disabled'
              : active
                ? 'text-accent-amber'
                : 'text-studio-muted'}
          >
            {m.eq.community.regions[entry.id]}
          </span>
        {/snippet}
      </LiquidGlassSegment>

      <LiquidGlassSegment
        items={AUTH_TAB_ITEMS}
        value={authTab}
        layout="fit"
        role="tablist"
        ariaLabel={m.eq.community.authTabSignIn}
        slotName="community-auth-tabs"
        accent="cyan"
        disabled={busy}
        trackClass="rounded-lg p-0.5 text-[11px]"
        itemClass="flex items-center justify-center rounded-md px-2.5 py-1 font-medium"
        onChange={(tab) => switchAuthTab(tab)}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={busy
              ? 'text-studio-disabled'
              : active
                ? 'text-accent-cyan'
                : 'text-studio-muted'}
          >
            {entry.id === 'login' ? m.eq.community.authTabSignIn : m.eq.community.authTabRegister}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>

    {#if formattedAuthError}
      <StatusBanner variant="danger" compact>
        {#snippet icon()}
          <AlertCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
        {/snippet}
        <p class="text-xs leading-relaxed text-studio-ink">{formattedAuthError}</p>
        {#snippet action()}
          {#if authErrorReason === 'community_account_not_found' && authTab === 'login'}
            <button
              type="button"
              onclick={openRegisterFromLogin}
              class="inline-flex items-center gap-1 rounded-lg border border-accent-cyan/50 bg-accent-cyan/15 px-2.5 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/25"
            >
              <UserPlus class="h-3.5 w-3.5" />
              <span>{m.eq.community.quickRegisterButton}</span>
            </button>
          {:else if authErrorReason === 'community_email_exists' && authTab === 'register'}
            <button
              type="button"
              onclick={openLoginFromRegister}
              class="inline-flex items-center gap-1 rounded-lg border border-accent-cyan/50 bg-accent-cyan/15 px-2.5 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/25"
            >
              <UserCheck class="h-3.5 w-3.5" />
              <span>{m.eq.community.quickSignInButton}</span>
            </button>
          {:else if authErrorReason === 'community_phone_password_unsupported' || authErrorReason === 'community_phone_not_bound'}
            <button
              type="button"
              onclick={() => void handleOpenCommunityWeb()}
              class="inline-flex items-center gap-1 rounded-lg border border-accent-amber/50 bg-accent-amber/15 px-2.5 py-1 text-[11px] font-medium text-accent-amber hover:bg-accent-amber/25"
            >
              <ExternalLink class="h-3.5 w-3.5" />
              <span>{m.eq.community.quickOpenWebButton}</span>
            </button>
          {/if}
        {/snippet}
      </StatusBanner>
    {/if}

    {#if authTab === 'login'}
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void handleLogin();
        }}
        class="space-y-3"
      >
        <div class="space-y-1">
          <label for="community-modal-account" class="block text-[11px] text-studio-muted">
            {m.eq.community.accountLabel}
          </label>
          <input
            id="community-modal-account"
            type="text"
            autocomplete="username"
            disabled={busy}
            bind:value={loginAccount}
            oninput={clearAuthFeedback}
            placeholder={m.eq.community.accountPlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
          />
        </div>

        <div class="space-y-1">
          <label for="community-modal-password" class="block text-[11px] text-studio-muted">
            {m.eq.community.passwordLabel}
          </label>
          <div class="relative">
            <input
              id="community-modal-password"
              type={showLoginPassword ? 'text' : 'password'}
              autocomplete="current-password"
              disabled={busy}
              bind:value={loginSecret}
              oninput={clearAuthFeedback}
              placeholder={m.eq.community.passwordPlaceholder}
              class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg py-2 pr-9 pl-3 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
            <button
              type="button"
              disabled={busy}
              onclick={() => (showLoginPassword = !showLoginPassword)}
              aria-label={showLoginPassword
                ? m.eq.community.hidePasswordAriaLabel
                : m.eq.community.showPasswordAriaLabel}
              class="studio-focus-ring absolute inset-y-0 right-1.5 my-auto inline-flex h-6 w-6 items-center justify-center rounded-md text-studio-subtle hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
            >
              {#if showLoginPassword}
                <EyeOff class="h-3.5 w-3.5" />
              {:else}
                <Eye class="h-3.5 w-3.5" />
              {/if}
            </button>
          </div>
        </div>

        <button
          type="submit"
          disabled={busy || !loginAccount.trim() || !loginSecret.trim()}
          class="studio-focus-ring studio-disabled-accent w-full rounded-xl border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
        >
          {m.eq.community.submitLoginButton}
        </button>
      </form>
    {:else}
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void handleRegister();
        }}
        class="space-y-2.5"
      >
        <div class="space-y-1">
          <label for="community-reg-username" class="block text-[11px] text-studio-muted">
            {m.eq.community.register.usernameLabel}
          </label>
          <input
            id="community-reg-username"
            type="text"
            autocomplete="username"
            maxlength={COMMUNITY_REGISTER_LIMITS.USERNAME_MAX}
            disabled={busy}
            bind:value={registerUsername}
            oninput={clearAuthFeedback}
            placeholder={m.eq.community.register.usernamePlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
          />
          {#if registerUsernameError}
            <p role="alert" class="text-[11px] text-accent-rose">{registerUsernameError}</p>
          {/if}
        </div>

        <div class="space-y-1">
          <label for="community-reg-email" class="block text-[11px] text-studio-muted">
            {m.eq.community.register.emailLabel}
          </label>
          <div class="flex items-center gap-2">
            <input
              id="community-reg-email"
              type="email"
              autocomplete="email"
              maxlength={COMMUNITY_REGISTER_LIMITS.EMAIL_MAX}
              disabled={busy}
              bind:value={registerEmail}
              oninput={() => {
                clearAuthFeedback();
                emailCodeSentTo = null;
              }}
              placeholder={m.eq.community.register.emailPlaceholder}
              class="studio-focus-ring studio-disabled-input min-w-0 flex-1 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
            <button
              type="button"
              disabled={busy ||
                emailCodeSending ||
                emailCodeCooldown > 0 ||
                !isRegisterEmailValid}
              onclick={() => void handleSendEmailCode()}
              class="studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1 rounded-xl border border-accent-cyan/50 bg-accent-cyan/12 px-2.5 py-1.5 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/22"
            >
              <Mail class="h-3.5 w-3.5" />
              <span class="tabular-nums">
                {#if emailCodeSending}
                  {m.eq.community.register.sendingCodeButton}
                {:else if emailCodeCooldown > 0}
                  {m.eq.community.register.resendCodeCountdown(emailCodeCooldown)}
                {:else}
                  {m.eq.community.register.sendCodeButton}
                {/if}
              </span>
            </button>
          </div>
          {#if registerEmailError}
            <p role="alert" class="text-[11px] text-accent-rose">{registerEmailError}</p>
          {/if}
        </div>

        <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          <div class="space-y-1">
            <label for="community-reg-code" class="block text-[11px] text-studio-muted">
              {m.eq.community.register.codeLabel}
            </label>
            <input
              id="community-reg-code"
              type="text"
              inputmode="numeric"
              autocomplete="one-time-code"
              disabled={busy}
              bind:value={registerCode}
              oninput={clearAuthFeedback}
              placeholder={m.eq.community.register.codePlaceholder}
              class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
          </div>

          <div class="space-y-1">
            <label for="community-reg-password" class="block text-[11px] text-studio-muted">
              {m.eq.community.register.passwordLabel}
            </label>
            <div class="relative">
              <input
                id="community-reg-password"
                type={showRegisterPassword ? 'text' : 'password'}
                autocomplete="new-password"
                maxlength={COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX}
                disabled={busy}
                bind:value={registerPassword}
                oninput={clearAuthFeedback}
                placeholder={m.eq.community.register.passwordPlaceholder}
                class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg py-1.5 pr-8 pl-3 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
              />
              <button
                type="button"
                disabled={busy}
                onclick={() => (showRegisterPassword = !showRegisterPassword)}
                aria-label={showRegisterPassword
                  ? m.eq.community.hidePasswordAriaLabel
                  : m.eq.community.showPasswordAriaLabel}
                class="studio-focus-ring absolute inset-y-0 right-1 my-auto inline-flex h-6 w-6 items-center justify-center rounded-md text-studio-subtle hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
              >
                {#if showRegisterPassword}
                  <EyeOff class="h-3.5 w-3.5" />
                {:else}
                  <Eye class="h-3.5 w-3.5" />
                {/if}
              </button>
            </div>
            {#if registerPasswordError}
              <p role="alert" class="text-[11px] text-accent-rose">{registerPasswordError}</p>
            {/if}
          </div>
        </div>

        <div class="space-y-1">
          <label for="community-reg-confirm" class="block text-[11px] text-studio-muted">
            {m.eq.community.register.confirmPasswordLabel}
          </label>
          <input
            id="community-reg-confirm"
            type={showRegisterPassword ? 'text' : 'password'}
            autocomplete="new-password"
            maxlength={COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX}
            disabled={busy}
            bind:value={registerConfirmPassword}
            oninput={clearAuthFeedback}
            placeholder={m.eq.community.register.confirmPasswordPlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
          />
          {#if registerConfirmError}
            <p role="alert" class="text-[11px] text-accent-rose">{registerConfirmError}</p>
          {/if}
        </div>

        {#if emailCodeSentTo}
          <StatusBanner variant="info" compact>
            {#snippet icon()}
              <Mail class="mt-0.5 h-3.5 w-3.5 text-accent-cyan" />
            {/snippet}
            <p class="text-xs text-studio-ink">
              {m.eq.community.register.codeSentNotice(emailCodeSentTo)}
            </p>
          </StatusBanner>
        {/if}

        <button
          type="submit"
          disabled={busy || !canSubmitRegister}
          class="studio-focus-ring studio-disabled-accent inline-flex w-full items-center justify-center gap-1.5 rounded-xl border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
        >
          <UserPlus class="h-3.5 w-3.5" />
          <span>
            {actionPending
              ? m.eq.community.register.submittingButton
              : m.eq.community.register.submitButton}
          </span>
        </button>
      </form>
    {/if}

    <div class="border-t border-studio-border-soft pt-2.5">
      <button
        type="button"
        onclick={() => void handleOpenCommunityWeb()}
        class="inline-flex max-w-full items-center gap-1.5 text-left text-[11px] text-studio-muted transition-colors hover:text-accent-cyan"
      >
        <ExternalLink class="h-3.5 w-3.5 shrink-0" />
        <span class="break-words">{m.eq.community.webPortalButton}</span>
      </button>
    </div>
  </div>
</AppModal>
