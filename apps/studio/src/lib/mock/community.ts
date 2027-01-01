import { COMMUNITY_REGISTER_LIMITS, COMMUNITY_WEB_URLS, PEQ_LIMITS } from '../constants';
import {
  DEV_MOCK_AVATAR_PATH_MAP,
  DEV_MOCK_COMMUNITY_TAGS,
  DEV_MOCK_OFFICIAL_FR_CATALOG,
  DEV_MOCK_REFERENCE_CURVE_POINTS,
  DEV_MOCK_USER_AVATAR_DATA_URL,
} from '../defaults';
import type { StudioTransport } from '../transport';
import type { CommunityCommentDto, CommunityListParams, CommunityPresetRemoteDto } from '../types';
import { isMainlandCnPhone, isValidCommunityEmail } from '../validation';
import { validatePreGain } from './peq';
import { clone, emptyCommunitySession, type MockContext, makeError } from './state';

function maskAccountHint(raw: string): string {
  const t = raw.trim();
  if (t.length <= 3) return '***';
  const at = t.indexOf('@');
  return at > 1 ? `${t.slice(0, 2)}***${t.slice(at)}` : `${t.slice(0, 2)}***${t.slice(-2)}`;
}

function requireSignedIn(ctx: MockContext, action: string): void {
  if (!ctx.communitySession.signedIn) {
    throw makeError('INVALID_ARGS', `Sign in to MOONDROP Hub before ${action}`, {
      reason: 'community_auth_required',
    });
  }
}

const recScore = (a: CommunityPresetRemoteDto) =>
  (a.isFeatured ? 4_000 : 0) +
  (a.verified ? 1_500 : 0) +
  a.likes * 2 +
  a.favoritesCount * 3 +
  a.downloads * 0.05;

export type CommunityHandlers = Required<
  Pick<
    StudioTransport,
    | 'getCommunitySession'
    | 'loginCommunity'
    | 'communitySendEmailCode'
    | 'communityRegister'
    | 'openCommunityWeb'
    | 'logoutCommunity'
    | 'listCommunityPresets'
    | 'recordCommunityDownload'
    | 'toggleCommunityLike'
    | 'toggleCommunityFavorite'
    | 'listCommunityFavorites'
    | 'listMyCommunityPresets'
    | 'deleteCommunityPreset'
    | 'listCommunityTags'
    | 'listCommunityComments'
    | 'postCommunityComment'
    | 'fetchCommunityAvatar'
    | 'fetchOfficialFrCatalog'
    | 'fetchReferenceCurvePoints'
    | 'publishCommunityPreset'
  >
>;

export function createCommunityHandlers(ctx: MockContext): CommunityHandlers {
  return {
    async getCommunitySession() {
      await ctx.beforeRpcCall('getCommunitySession');
      return { ...ctx.communitySession };
    },
    async loginCommunity(req) {
      await ctx.beforeRpcCall('loginCommunity');
      if (req.authMode === 'code')
        throw makeError('INVALID_ARGS', 'Verification code sign-in is not supported', {
          reason: 'community_code_login_unsupported',
          authMode: 'code',
        });
      const account = req.account.trim();
      if (!account || !req.secret.trim())
        throw makeError('INVALID_ARGS', 'Account and password are required', {
          reason: 'community_credentials_required',
        });
      if (isMainlandCnPhone(account))
        throw makeError('INVALID_ARGS', 'Phone + password sign-in is not supported', {
          reason: 'community_phone_password_unsupported',
        });
      const isEmail = isValidCommunityEmail(account);
      const name = isEmail ? `MM3A_${req.region.toUpperCase()}` : account;
      ctx.communitySession = {
        signedIn: true,
        region: req.region,
        accountHint: maskAccountHint(account),
        nickname: name,
        expiresAtEpochSec: Math.floor(Date.now() / 1_000) + 3_600,
        username: name,
        userUuid: `user-${req.region}-mm3a-01`,
        email: isEmail ? maskAccountHint(account) : `${name.toLowerCase()}@hub.local`,
        bio: 'MM3A Studio 近场声学调音师 · VDSF 桌面参考',
        avatarUrl: '/avatars/user-acoustic.svg',
        avatarDataUrl: DEV_MOCK_USER_AVATAR_DATA_URL,
        publishedCount: ctx.myPresetIds.size,
        favoritesCount: ctx.communityPresets.filter((item) => item.favorited).length,
      };
      return { ...ctx.communitySession };
    },
    async communitySendEmailCode(_region, email) {
      await ctx.beforeRpcCall('communitySendEmailCode');
      if (!isValidCommunityEmail(email))
        throw makeError('INVALID_ARGS', 'Invalid email address', {
          reason: 'community_invalid_args',
          field: 'email',
        });
    },
    async communityRegister(req) {
      await ctx.beforeRpcCall('communityRegister');
      const username = req.username.trim();
      const email = req.email.trim();
      const uLen = [...username].length;
      const pLen = [...req.password].length;
      if (
        uLen < COMMUNITY_REGISTER_LIMITS.USERNAME_MIN ||
        uLen > COMMUNITY_REGISTER_LIMITS.USERNAME_MAX ||
        !isValidCommunityEmail(email) ||
        pLen < COMMUNITY_REGISTER_LIMITS.PASSWORD_MIN ||
        pLen > COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX ||
        !req.code.trim()
      )
        throw makeError('INVALID_ARGS', 'Registration fields failed boundary validation', {
          reason: 'community_invalid_args',
        });
      return { region: req.region, username, emailHint: maskAccountHint(email) };
    },
    async openCommunityWeb(region) {
      await ctx.beforeRpcCall('openCommunityWeb');
      return COMMUNITY_WEB_URLS[region];
    },
    async logoutCommunity() {
      await ctx.beforeRpcCall('logoutCommunity');
      ctx.communitySession = emptyCommunitySession(ctx.communitySession.region);
      return { ...ctx.communitySession };
    },
    async listCommunityPresets(params) {
      await ctx.beforeRpcCall('listCommunityPresets');
      const p: CommunityListParams =
        typeof params === 'string' ? { query: params } : (params ?? {});
      const q = p.query?.trim().toLowerCase() ?? '';
      const rawTag = p.tagId?.trim() ?? '';
      const tagVal = (
        DEV_MOCK_COMMUNITY_TAGS.find(
          (t) => t.uuid === rawTag || t.title.toLowerCase() === rawTag.toLowerCase(),
        )?.title ?? rawTag
      ).toLowerCase();
      let filtered = [...ctx.communityPresets];
      if (p.featuredOnly) filtered = filtered.filter((i) => i.isFeatured || i.verified);
      if (q)
        filtered = filtered.filter((i) =>
          [i.title, i.summary, i.author, i.tag, ...i.tags].some((s) => s.toLowerCase().includes(q)),
        );
      if (tagVal)
        filtered = filtered.filter(
          (i) => i.tag.toLowerCase() === tagVal || i.tags.some((t) => t.toLowerCase() === tagVal),
        );
      const sort = p.sort ?? 'downloads';
      filtered.sort((a, b) =>
        sort === 'likes'
          ? b.likes - a.likes || b.downloads - a.downloads
          : sort === 'favorites'
            ? b.favoritesCount - a.favoritesCount || b.likes - a.likes
            : sort === 'comments'
              ? b.commentsCount - a.commentsCount || b.likes - a.likes
              : sort === 'recommended'
                ? recScore(b) - recScore(a)
                : b.downloads - a.downloads || b.likes - a.likes,
      );
      const page = p.page && p.page >= 1 ? p.page : 1;
      const pageSize = p.pageSize && p.pageSize >= 1 ? p.pageSize : 20;
      const start = (page - 1) * pageSize;
      const slice = filtered.slice(start, start + pageSize);
      return {
        items: slice.map((i) => clone(i)),
        total: filtered.length,
        page,
        pageSize,
        hasMore: start + slice.length < filtered.length,
      };
    },
    async recordCommunityDownload(presetId) {
      await ctx.beforeRpcCall('recordCommunityDownload');
      const target = ctx.communityPresets.find((i) => i.id === presetId);
      if (target) target.downloads += 1;
    },
    async toggleCommunityLike(presetId) {
      await ctx.beforeRpcCall('toggleCommunityLike');
      const target = ctx.communityPresets.find((i) => i.id === presetId);
      if (!target)
        throw makeError('INVALID_ARGS', `Unknown community preset: ${presetId}`, {
          reason: 'community_preset_not_found',
          presetId,
        });
      target.liked = !target.liked;
      target.likes = Math.max(0, target.likes + (target.liked ? 1 : -1));
      return { liked: target.liked, likes: target.likes };
    },
    async toggleCommunityFavorite(presetId) {
      await ctx.beforeRpcCall('toggleCommunityFavorite');
      const target = ctx.communityPresets.find((i) => i.id === presetId);
      if (!target)
        throw makeError('INVALID_ARGS', `Unknown community preset: ${presetId}`, {
          reason: 'community_preset_not_found',
          presetId,
        });
      target.favorited = !target.favorited;
      target.favoritesCount = Math.max(0, target.favoritesCount + (target.favorited ? 1 : -1));
      if (ctx.communitySession.signedIn)
        ctx.communitySession.favoritesCount = ctx.communityPresets.filter(
          (p) => p.favorited,
        ).length;
      return { favorited: target.favorited, favoritesCount: target.favoritesCount };
    },
    async listCommunityFavorites() {
      await ctx.beforeRpcCall('listCommunityFavorites');
      return ctx.communityPresets.filter((i) => i.favorited).map((i) => clone(i));
    },
    async listMyCommunityPresets() {
      await ctx.beforeRpcCall('listMyCommunityPresets');
      if (!ctx.communitySession.signedIn) return [];
      const { nickname, username } = ctx.communitySession;
      return ctx.communityPresets
        .filter(
          (i) =>
            ctx.myPresetIds.has(i.id) ||
            (nickname !== null && i.author === nickname) ||
            (Boolean(username) && i.author === username),
        )
        .map((i) => clone(i));
    },
    async deleteCommunityPreset(presetId) {
      await ctx.beforeRpcCall('deleteCommunityPreset');
      requireSignedIn(ctx, 'deleting presets');
      const prevLen = ctx.communityPresets.length;
      ctx.communityPresets = ctx.communityPresets.filter((i) => i.id !== presetId);
      if (ctx.communityPresets.length < prevLen) {
        ctx.myPresetIds.delete(presetId);
        ctx.communitySession.publishedCount = ctx.myPresetIds.size;
        ctx.communitySession.favoritesCount = ctx.communityPresets.filter(
          (p) => p.favorited,
        ).length;
      }
    },
    async listCommunityTags() {
      await ctx.beforeRpcCall('listCommunityTags');
      return DEV_MOCK_COMMUNITY_TAGS.map((t) => ({ ...t }));
    },
    async listCommunityComments(presetId) {
      await ctx.beforeRpcCall('listCommunityComments');
      const id = presetId.trim();
      if (!id)
        throw makeError('INVALID_ARGS', 'Preset ID cannot be empty', {
          reason: 'community_preset_not_found',
        });
      return (ctx.communityComments.get(id) ?? []).map((i) => ({ ...i }));
    },
    async postCommunityComment(presetId, content) {
      await ctx.beforeRpcCall('postCommunityComment');
      requireSignedIn(ctx, 'posting comments');
      const id = presetId.trim();
      if (!id)
        throw makeError('INVALID_ARGS', 'Preset ID cannot be empty', {
          reason: 'community_preset_not_found',
        });
      const text = content.trim();
      if (!text)
        throw makeError('INVALID_ARGS', 'Comment content cannot be empty', {
          reason: 'community_invalid_args',
        });
      if (Array.from(text).length > 500)
        throw makeError('INVALID_ARGS', 'Comment exceeds 500 chars', {
          reason: 'community_invalid_args',
          maxChars: 500,
        });
      const created: CommunityCommentDto = {
        id: `cmt-mock-${Date.now()}-${Math.floor(Math.random() * 1_000)}`,
        peqConfigId: id,
        author:
          ctx.communitySession.nickname ??
          ctx.communitySession.username ??
          ctx.communitySession.accountHint ??
          'MM3A User',
        avatarUrl: ctx.communitySession.avatarDataUrl ?? DEV_MOCK_USER_AVATAR_DATA_URL,
        content: text,
        createdAtMs: Date.now(),
      };
      ctx.communityComments.set(id, [created, ...(ctx.communityComments.get(id) ?? [])]);
      const target = ctx.communityPresets.find((i) => i.id === id);
      if (target) target.commentsCount += 1;
      return { ...created };
    },
    async fetchCommunityAvatar(avatarPath) {
      await ctx.beforeRpcCall('fetchCommunityAvatar');
      const t = avatarPath.trim();
      return !t
        ? null
        : t.startsWith('data:image/')
          ? t
          : (DEV_MOCK_AVATAR_PATH_MAP[t] ?? DEV_MOCK_USER_AVATAR_DATA_URL);
    },
    async fetchOfficialFrCatalog() {
      await ctx.beforeRpcCall('fetchOfficialFrCatalog');
      return clone(DEV_MOCK_OFFICIAL_FR_CATALOG);
    },
    async fetchReferenceCurvePoints(filePath) {
      await ctx.beforeRpcCall('fetchReferenceCurvePoints');
      const matched = DEV_MOCK_REFERENCE_CURVE_POINTS[filePath.trim()];
      if (!matched)
        throw makeError('INVALID_ARGS', `Unknown reference curve: ${filePath}`, {
          reason: 'reference_curve_not_found',
          filePath,
        });
      return matched.map((pt) => ({ ...pt }));
    },
    async publishCommunityPreset(req) {
      await ctx.beforeRpcCall('publishCommunityPreset');
      requireSignedIn(ctx, 'publishing presets');
      if (!req.title.trim())
        throw makeError('INVALID_ARGS', 'Preset title cannot be empty', {
          reason: 'community_title_required',
        });
      if (req.bands.length !== PEQ_LIMITS.BAND_COUNT)
        throw makeError('INVALID_ARGS', `Preset must contain ${PEQ_LIMITS.BAND_COUNT} PEQ bands`, {
          reason: 'peq_band_count_invalid',
          actualCount: req.bands.length,
          expectedCount: PEQ_LIMITS.BAND_COUNT,
        });
      const tag = req.tag.trim() || 'Community';
      const created: CommunityPresetRemoteDto = {
        id: `hub-user-${Date.now()}`,
        title: req.title.trim(),
        summary: req.summary.trim() || 'MM3A Studio 8-band PEQ tuning',
        tag,
        tags: [tag],
        author: ctx.communitySession.nickname ?? 'MM3A User',
        region: req.region,
        downloads: 1,
        likes: 1,
        liked: true,
        favoritesCount: 0,
        favorited: false,
        commentsCount: 0,
        isFeatured: false,
        verified: false,
        authorAvatarUrl: ctx.communitySession.avatarUrl ?? '/avatars/user-acoustic.svg',
        authorAvatarDataUrl: ctx.communitySession.avatarDataUrl ?? DEV_MOCK_USER_AVATAR_DATA_URL,
        createdAt: new Date().toISOString(),
        bands: req.bands.map((b) => ({ ...b })),
        preGainDb: validatePreGain(req.preGainDb),
      };
      ctx.communityPresets = [created, ...ctx.communityPresets];
      ctx.myPresetIds.add(created.id);
      ctx.communitySession.publishedCount = ctx.myPresetIds.size;
      return clone(created);
    },
  };
}
