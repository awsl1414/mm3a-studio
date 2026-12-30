import { COMMUNITY_REGISTER_LIMITS } from '../constants';
import type { CommunityStore } from '../stores/community.svelte';
import type { CommunityRegion } from '../types';
import { isMainlandCnPhone, isValidCommunityEmail } from '../validation';

export interface CommunityAuthFormOptions {
  readonly community: CommunityStore;
  readonly initialRegion?: CommunityRegion;
  readonly onAuthModalChange?: (open: boolean) => void;
}

/**
 * 水月雨社区认证表单控制器（Svelte 5 Runes）：
 * 直接消费 `CommunityStore`，封装登录、注册、邮箱验证码倒计时、登出与官方网页跳转流程，
 * 提交或关闭弹窗后立即清空敏感密码草稿，避免凭据常驻响应式内存。
 */
export class CommunityAuthFormController {
  authTab = $state<'login' | 'register'>('login');
  loginRegion = $state<CommunityRegion>('cn');
  loginAccount = $state('');
  loginSecret = $state('');
  showLoginPassword = $state(false);

  registerUsername = $state('');
  registerEmail = $state('');
  registerCode = $state('');
  registerPassword = $state('');
  registerConfirmPassword = $state('');
  showRegisterPassword = $state(false);
  emailCodeSending = $state(false);
  emailCodeCooldown = $state(0);
  emailCodeSentTo = $state<string | null>(null);
  actionPending = $state(false);

  private emailCodeTimer: ReturnType<typeof setInterval> | null = null;
  private readonly options: CommunityAuthFormOptions;

  constructor(options: CommunityAuthFormOptions) {
    this.options = options;
    if (options.initialRegion) {
      this.loginRegion = options.initialRegion;
    }
  }

  busy = $derived.by(() => this.options.community.loading || this.actionPending);

  authErrorReason = $derived.by(() =>
    typeof this.options.community.authError?.details?.reason === 'string'
      ? this.options.community.authError.details.reason
      : null,
  );

  registerUsernameLen = $derived([...this.registerUsername.trim()].length);
  isRegisterUsernameValid = $derived(
    this.registerUsernameLen >= COMMUNITY_REGISTER_LIMITS.USERNAME_MIN &&
      this.registerUsernameLen <= COMMUNITY_REGISTER_LIMITS.USERNAME_MAX,
  );
  hasRegisterUsernameError = $derived(
    this.registerUsername.trim().length > 0 && !this.isRegisterUsernameValid,
  );

  isRegisterEmailValid = $derived(isValidCommunityEmail(this.registerEmail));
  hasRegisterEmailError = $derived(
    this.registerEmail.trim().length > 0 && !this.isRegisterEmailValid,
  );

  registerPasswordLen = $derived([...this.registerPassword].length);
  isRegisterPasswordValid = $derived(
    this.registerPasswordLen >= COMMUNITY_REGISTER_LIMITS.PASSWORD_MIN &&
      this.registerPasswordLen <= COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX,
  );
  hasRegisterPasswordError = $derived(
    this.registerPassword.length > 0 && !this.isRegisterPasswordValid,
  );

  isRegisterConfirmValid = $derived(
    this.registerConfirmPassword.length > 0 &&
      this.registerConfirmPassword === this.registerPassword,
  );
  hasRegisterConfirmError = $derived(
    this.registerConfirmPassword.length > 0 &&
      this.registerConfirmPassword !== this.registerPassword,
  );

  canSubmitLogin = $derived(
    !this.busy && this.loginAccount.trim().length > 0 && this.loginSecret.trim().length > 0,
  );

  canSubmitRegister = $derived(
    this.isRegisterUsernameValid &&
      this.isRegisterEmailValid &&
      this.registerCode.trim().length > 0 &&
      this.isRegisterPasswordValid &&
      this.isRegisterConfirmValid,
  );

  stopEmailCodeTimer(): void {
    if (this.emailCodeTimer) {
      clearInterval(this.emailCodeTimer);
      this.emailCodeTimer = null;
    }
  }

  clearSecrets(): void {
    this.loginSecret = '';
    this.registerPassword = '';
    this.registerConfirmPassword = '';
    this.registerCode = '';
    this.showLoginPassword = false;
    this.showRegisterPassword = false;
  }

  destroy(): void {
    this.stopEmailCodeTimer();
    this.clearSecrets();
  }

  handleModalOpenChange(nextOpen: boolean): void {
    if (!nextOpen) {
      this.options.community.clearAuthError();
      this.clearSecrets();
    }
    this.options.onAuthModalChange?.(nextOpen);
  }

  clearAuthFeedback(): void {
    this.options.community.clearAuthError();
  }

  switchAuthTab(tab: 'login' | 'register'): void {
    if (this.authTab === tab) return;
    this.authTab = tab;
    this.clearAuthFeedback();
  }

  selectLoginRegion(region: CommunityRegion): void {
    if (this.loginRegion === region) return;
    this.loginRegion = region;
    this.clearAuthFeedback();
  }

  openRegisterFromLogin(): void {
    const trimmed = this.loginAccount.trim();
    if (isValidCommunityEmail(trimmed) && !this.registerEmail.trim()) {
      this.registerEmail = trimmed;
    } else if (trimmed.length > 0 && !isMainlandCnPhone(trimmed) && !this.registerUsername.trim()) {
      this.registerUsername = trimmed;
    }
    this.switchAuthTab('register');
  }

  openLoginFromRegister(): void {
    const trimmedEmail = this.registerEmail.trim();
    if (isValidCommunityEmail(trimmedEmail)) {
      this.loginAccount = trimmedEmail;
    }
    this.switchAuthTab('login');
  }

  async login(): Promise<boolean> {
    if (!this.canSubmitLogin) return false;
    this.actionPending = true;
    const secretToSend = this.loginSecret;
    // 立即清空本地响应式密码状态，避免敏感凭据驻留内存
    this.loginSecret = '';
    try {
      const ok = await this.options.community.login({
        region: this.loginRegion,
        authMode: 'password',
        account: this.loginAccount.trim(),
        secret: secretToSend,
      });
      if (ok) {
        this.showLoginPassword = false;
        this.options.onAuthModalChange?.(false);
        await this.options.community.refreshAll();
      }
      return ok;
    } finally {
      this.actionPending = false;
    }
  }

  async sendEmailCode(): Promise<boolean> {
    if (
      this.busy ||
      this.emailCodeSending ||
      this.emailCodeCooldown > 0 ||
      !this.isRegisterEmailValid
    ) {
      return false;
    }
    const targetEmail = this.registerEmail.trim();
    this.emailCodeSending = true;
    this.emailCodeSentTo = null;
    try {
      const ok = await this.options.community.sendEmailCode(this.loginRegion, targetEmail);
      if (ok) {
        this.emailCodeSentTo = targetEmail;
        this.emailCodeCooldown = COMMUNITY_REGISTER_LIMITS.EMAIL_CODE_COOLDOWN_SEC;
        this.stopEmailCodeTimer();
        this.emailCodeTimer = setInterval(() => {
          if (this.emailCodeCooldown <= 1) {
            this.emailCodeCooldown = 0;
            this.stopEmailCodeTimer();
          } else {
            this.emailCodeCooldown -= 1;
          }
        }, 1_000);
      }
      return ok;
    } finally {
      this.emailCodeSending = false;
    }
  }

  async register(): Promise<boolean> {
    if (this.busy || !this.canSubmitRegister) return false;
    this.actionPending = true;
    const emailSnapshot = this.registerEmail.trim();
    const payload = {
      region: this.loginRegion,
      username: this.registerUsername.trim(),
      email: emailSnapshot,
      password: this.registerPassword,
      code: this.registerCode.trim(),
    };
    try {
      const created = await this.options.community.register(payload);
      if (created) {
        this.clearSecrets();
        this.registerUsername = '';
        this.registerEmail = '';
        this.emailCodeSentTo = null;
        this.emailCodeCooldown = 0;
        this.stopEmailCodeTimer();
        this.loginAccount = emailSnapshot;
        this.authTab = 'login';
        return true;
      }
      return false;
    } finally {
      this.actionPending = false;
    }
  }

  async logout(): Promise<boolean> {
    if (this.busy) return false;
    this.actionPending = true;
    try {
      return await this.options.community.logout();
    } finally {
      this.actionPending = false;
    }
  }

  async openCommunityWeb(): Promise<string | null> {
    return this.options.community.openWeb(this.loginRegion);
  }
}
