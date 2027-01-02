<script lang="ts">
import {
  AlertCircle,
  ExternalLink,
  Eye,
  EyeOff,
  Loader2,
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
import { CommunityAuthFormController } from '../../lib/controllers/community-auth-form.svelte';
import { formatCommandError } from '../../lib/i18n';
import { communityStore, themeStore } from '../../lib/stores';
import { useViewI18n } from '../../lib/view-active-context';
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

const form = new CommunityAuthFormController({
  community: communityStore,
  initialRegion: themeStore.communityDefaultRegion,
  onAuthModalChange: (open) => onAuthModalChange(open),
});

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let session = $derived(communityStore.session);
let busy = $derived(form.busy);

let displayName = $derived(session.nickname ?? session.username ?? session.accountHint ?? 'MM3A');
let handleText = $derived(
  session.username ? `@${session.username}` : session.email ? session.email : session.accountHint,
);
let publishedCount = $derived(session.publishedCount ?? 0);
let favoritesCount = $derived(session.favoritesCount ?? communityStore.localFavoriteIds.length);

let formattedAuthError = $derived(
  communityStore.authError
    ? formatCommandError(communityStore.authError, m, viewI18n.locale)
    : null,
);

let registerUsernameError = $derived(
  form.hasRegisterUsernameError
    ? m.eq.community.register.usernameLengthError(
        COMMUNITY_REGISTER_LIMITS.USERNAME_MIN,
        COMMUNITY_REGISTER_LIMITS.USERNAME_MAX,
      )
    : null,
);
let registerEmailError = $derived(
  form.hasRegisterEmailError ? m.eq.community.register.emailInvalidError : null,
);
let registerPasswordError = $derived(
  form.hasRegisterPasswordError
    ? m.eq.community.register.passwordLengthError(
        COMMUNITY_REGISTER_LIMITS.PASSWORD_MIN,
        COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX,
      )
    : null,
);
let registerConfirmError = $derived(
  form.hasRegisterConfirmError ? m.eq.community.register.confirmPasswordMismatchError : null,
);

onMount(() => () => form.destroy());
</script>

<div
  data-testid="community-account-banner"
  class="relative overflow-hidden rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface/92 p-4"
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
              class="inline-flex shrink-0 items-center rounded-full border border-accent-emerald/45 bg-accent-emerald/12 px-2.5 py-0.5 text-[10px] font-medium text-accent-emerald"
            >
              {m.eq.community.regions[session.region]}
            </span>
          </div>

          <p class="line-clamp-1 text-xs text-studio-muted">
            {session.bio?.trim() || m.eq.community.accountProfileBioEmpty}
          </p>

          <div class="flex flex-wrap items-center gap-2 pt-0.5">
            <span
              class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg/80 px-2.5 py-0.5 font-mono text-[10.5px] text-studio-muted tabular-nums"
            >
              <Sparkles class="h-3 w-3 text-accent-cyan" />
              {m.eq.community.accountStatPublished(publishedCount)}
            </span>
            <span
              class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg/80 px-2.5 py-0.5 font-mono text-[10.5px] text-studio-muted tabular-nums"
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
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-cyan px-4 py-2 text-xs font-semibold text-studio-on-accent shadow-sm transition-opacity hover:opacity-92"
        >
          <Send class="h-3.5 w-3.5" />
          <span>{m.eq.community.publishToggleButton}</span>
        </button>

        <button
          type="button"
          disabled={busy}
          onclick={() => void form.logout()}
          class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3.5 py-2 text-xs font-medium text-studio-muted transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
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
            form.authTab = 'login';
            onAuthModalChange(true);
          }}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent shadow-sm transition-opacity hover:opacity-92"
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
  onOpenChange={(nextOpen) => form.handleModalOpenChange(nextOpen)}
  title={m.eq.community.modalTitleAuth}
  maxWidth="md"
  closeDisabled={busy}
>
  {#snippet icon()}
    <UserCheck class="h-4 w-4 text-accent-amber" />
  {/snippet}

  <div class="space-y-3">
    <!-- 服务区域 + 登录/注册切换 -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <LiquidGlassSegment
        items={AUTH_REGION_ITEMS}
        value={form.loginRegion}
        layout="wrap"
        role="radiogroup"
        ariaLabel={m.settings.communityRegion.title}
        slotName="community-auth-regions"
        accent="amber"
        disabled={busy}
        trackClass="gap-1 p-1"
        itemClass="flex items-center justify-center px-2.5 py-1 text-center text-[10.5px] font-medium"
        onChange={(region) => form.selectLoginRegion(region)}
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
        value={form.authTab}
        layout="fit"
        role="tablist"
        ariaLabel={m.eq.community.authTabSignIn}
        slotName="community-auth-tabs"
        accent="cyan"
        disabled={busy}
        trackClass="rounded-full p-0.5 text-[11px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center rounded-full px-3 py-1 text-center font-medium"
        onChange={(tab) => form.switchAuthTab(tab)}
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
          {#if form.authErrorReason === 'community_account_not_found' && form.authTab === 'login'}
            <button
              type="button"
              onclick={() => form.openRegisterFromLogin()}
              class="inline-flex items-center gap-1 rounded-full border border-accent-cyan/50 bg-accent-cyan/15 px-3 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/25"
            >
              <UserPlus class="h-3.5 w-3.5" />
              <span>{m.eq.community.quickRegisterButton}</span>
            </button>
          {:else if form.authErrorReason === 'community_email_exists' && form.authTab === 'register'}
            <button
              type="button"
              onclick={() => form.openLoginFromRegister()}
              class="inline-flex items-center gap-1 rounded-full border border-accent-cyan/50 bg-accent-cyan/15 px-3 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/25"
            >
              <UserCheck class="h-3.5 w-3.5" />
              <span>{m.eq.community.quickSignInButton}</span>
            </button>
          {:else if form.authErrorReason === 'community_phone_password_unsupported' || form.authErrorReason === 'community_phone_not_bound'}
            <button
              type="button"
              onclick={() => void form.openCommunityWeb()}
              class="inline-flex items-center gap-1 rounded-full border border-accent-amber/50 bg-accent-amber/15 px-3 py-1 text-[11px] font-medium text-accent-amber hover:bg-accent-amber/25"
            >
              <ExternalLink class="h-3.5 w-3.5" />
              <span>{m.eq.community.quickOpenWebButton}</span>
            </button>
          {/if}
        {/snippet}
      </StatusBanner>
    {/if}

    {#if form.authTab === 'login'}
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void form.login();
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
            bind:value={form.loginAccount}
            oninput={() => form.clearAuthFeedback()}
            placeholder={m.eq.community.accountPlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
          />
        </div>

        <div class="space-y-1">
          <label for="community-modal-password" class="block text-[11px] text-studio-muted">
            {m.eq.community.passwordLabel}
          </label>
          <div class="relative">
            <input
              id="community-modal-password"
              type={form.showLoginPassword ? 'text' : 'password'}
              autocomplete="current-password"
              disabled={busy}
              bind:value={form.loginSecret}
              oninput={() => form.clearAuthFeedback()}
              placeholder={m.eq.community.passwordPlaceholder}
              class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg py-2 pr-9 pl-3 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
            <button
              type="button"
              disabled={busy}
              onclick={() => (form.showLoginPassword = !form.showLoginPassword)}
              aria-label={form.showLoginPassword
                ? m.eq.community.hidePasswordAriaLabel
                : m.eq.community.showPasswordAriaLabel}
              class="studio-focus-ring absolute inset-y-0 right-1.5 my-auto inline-flex h-6 w-6 items-center justify-center rounded-full text-studio-subtle hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
            >
              {#if form.showLoginPassword}
                <EyeOff class="h-3.5 w-3.5" />
              {:else}
                <Eye class="h-3.5 w-3.5" />
              {/if}
            </button>
          </div>
        </div>

        <button
          type="submit"
          aria-busy={busy}
          disabled={!form.canSubmitLogin}
          class="studio-focus-ring studio-disabled-accent inline-flex w-full items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
        >
          {#if busy}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {/if}
          <span>{m.eq.community.submitLoginButton}</span>
        </button>
      </form>
    {:else}
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void form.register();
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
            bind:value={form.registerUsername}
            oninput={() => form.clearAuthFeedback()}
            placeholder={m.eq.community.register.usernamePlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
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
              bind:value={form.registerEmail}
              oninput={() => {
                form.clearAuthFeedback();
                form.emailCodeSentTo = null;
              }}
              placeholder={m.eq.community.register.emailPlaceholder}
              class="studio-focus-ring studio-disabled-input min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
            <button
              type="button"
              disabled={busy ||
                form.emailCodeSending ||
                form.emailCodeCooldown > 0 ||
                !form.isRegisterEmailValid}
              onclick={() => void form.sendEmailCode()}
              class="studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-3 py-1.5 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/22"
            >
              <Mail class="h-3.5 w-3.5" />
              <span class="tabular-nums">
                {#if form.emailCodeSending}
                  {m.eq.community.register.sendingCodeButton}
                {:else if form.emailCodeCooldown > 0}
                  {m.eq.community.register.resendCodeCountdown(form.emailCodeCooldown)}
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
              bind:value={form.registerCode}
              oninput={() => form.clearAuthFeedback()}
              placeholder={m.eq.community.register.codePlaceholder}
              class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
          </div>

          <div class="space-y-1">
            <label for="community-reg-password" class="block text-[11px] text-studio-muted">
              {m.eq.community.register.passwordLabel}
            </label>
            <div class="relative">
              <input
                id="community-reg-password"
                type={form.showRegisterPassword ? 'text' : 'password'}
                autocomplete="new-password"
                maxlength={COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX}
                disabled={busy}
                bind:value={form.registerPassword}
                oninput={() => form.clearAuthFeedback()}
                placeholder={m.eq.community.register.passwordPlaceholder}
                class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg py-1.5 pr-8 pl-3 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
              />
              <button
                type="button"
                disabled={busy}
                onclick={() => (form.showRegisterPassword = !form.showRegisterPassword)}
                aria-label={form.showRegisterPassword
                  ? m.eq.community.hidePasswordAriaLabel
                  : m.eq.community.showPasswordAriaLabel}
                class="studio-focus-ring absolute inset-y-0 right-1 my-auto inline-flex h-6 w-6 items-center justify-center rounded-full text-studio-subtle hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
              >
                {#if form.showRegisterPassword}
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
            type={form.showRegisterPassword ? 'text' : 'password'}
            autocomplete="new-password"
            maxlength={COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX}
            disabled={busy}
            bind:value={form.registerConfirmPassword}
            oninput={() => form.clearAuthFeedback()}
            placeholder={m.eq.community.register.confirmPasswordPlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
          />
          {#if registerConfirmError}
            <p role="alert" class="text-[11px] text-accent-rose">{registerConfirmError}</p>
          {/if}
        </div>

        {#if form.emailCodeSentTo}
          <StatusBanner variant="info" compact>
            {#snippet icon()}
              <Mail class="mt-0.5 h-3.5 w-3.5 text-accent-cyan" />
            {/snippet}
            <p class="text-xs text-studio-ink">
              {m.eq.community.register.codeSentNotice(form.emailCodeSentTo)}
            </p>
          </StatusBanner>
        {/if}

        <button
          type="submit"
          disabled={busy || !form.canSubmitRegister}
          class="studio-focus-ring studio-disabled-accent inline-flex w-full items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
        >
          <UserPlus class="h-3.5 w-3.5" />
          <span>
            {form.actionPending
              ? m.eq.community.register.submittingButton
              : m.eq.community.register.submitButton}
          </span>
        </button>
      </form>
    {/if}

    <div class="border-t border-studio-border-soft pt-2.5">
      <button
        type="button"
        onclick={() => void form.openCommunityWeb()}
        class="inline-flex max-w-full items-center gap-1.5 text-left text-[11px] text-studio-muted transition-colors hover:text-accent-cyan"
      >
        <ExternalLink class="h-3.5 w-3.5 shrink-0" />
        <span class="break-words">{m.eq.community.webPortalButton}</span>
      </button>
    </div>
  </div>
</AppModal>
