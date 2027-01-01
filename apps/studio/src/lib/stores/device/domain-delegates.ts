import type {
  CommandError,
  CommunityCommentDto,
  CommunityLoginRequest,
  CommunityPresetRemoteDto,
  CommunityRegion,
  CommunityRegisterRequest,
  CommunityRegisterResultDto,
  CommunityScope,
  CommunitySessionDto,
  CommunitySortMode,
  CommunityTagDto,
  DebugRamSnapshotDto,
  I2cRegisterSnapshot,
  LinuxUsbAuthResultDto,
  LinuxUsbPermissionStatusDto,
  PeqBand,
  PublishPresetRequest,
} from '../../types';
import type { CommunityStore } from '../community.svelte';
import type { DebugStore } from '../debug.svelte';
import type { LinuxUsbStore } from '../linux-usb.svelte';

/**
 * 领域 Store（Community / Debug / LinuxUSB）统一薄委托基类：
 * 供未迁移视图无缝消费唯一真源，同时保持 `DeviceStore` 主文件聚焦于设备控制与快照编排。
 */
export abstract class DeviceDomainDelegates {
  abstract readonly community: CommunityStore;
  abstract readonly debug: DebugStore;
  abstract readonly linuxUsb: LinuxUsbStore;

  get communitySession(): CommunitySessionDto {
    return this.community.session;
  }
  set communitySession(v: CommunitySessionDto) {
    this.community.session = v;
  }
  get communityPresets(): CommunityPresetRemoteDto[] {
    return this.community.presets;
  }
  set communityPresets(v: CommunityPresetRemoteDto[]) {
    this.community.presets = v;
  }
  get communityLoading(): boolean {
    return this.community.loading;
  }
  set communityLoading(v: boolean) {
    this.community.loading = v;
  }
  get communityAuthError(): CommandError | null {
    return this.community.authError;
  }
  set communityAuthError(v: CommandError | null) {
    this.community.authError = v;
  }
  get communityError(): CommandError | null {
    return this.community.error;
  }
  set communityError(v: CommandError | null) {
    this.community.error = v;
  }
  get communityCommentsError(): CommandError | null {
    return this.community.commentsError;
  }
  set communityCommentsError(v: CommandError | null) {
    this.community.commentsError = v;
  }
  get communityScope(): CommunityScope {
    return this.community.scope;
  }
  set communityScope(v: CommunityScope) {
    this.community.scope = v;
  }
  get communitySort(): CommunitySortMode {
    return this.community.sort;
  }
  set communitySort(v: CommunitySortMode) {
    this.community.sort = v;
  }
  get communitySelectedTag(): string | null {
    return this.community.selectedTag;
  }
  set communitySelectedTag(v: string | null) {
    this.community.selectedTag = v;
  }
  get communitySearchQuery(): string {
    return this.community.searchQuery;
  }
  set communitySearchQuery(v: string) {
    this.community.searchQuery = v;
  }
  get communityTags(): CommunityTagDto[] {
    return this.community.tags;
  }
  set communityTags(v: CommunityTagDto[]) {
    this.community.tags = v;
  }
  get localFavoriteIds(): string[] {
    return this.community.localFavoriteIds;
  }
  set localFavoriteIds(v: string[]) {
    this.community.localFavoriteIds = v;
  }
  get favoriteCommunityPresets(): CommunityPresetRemoteDto[] {
    return this.community.favoritePresets;
  }
  set favoriteCommunityPresets(v: CommunityPresetRemoteDto[]) {
    this.community.favoritePresets = v;
  }
  get hasLoadedFavoritePresets(): boolean {
    return this.community.hasLoadedFavoritePresets;
  }
  set hasLoadedFavoritePresets(v: boolean) {
    this.community.hasLoadedFavoritePresets = v;
  }
  get hubSignedIn(): boolean {
    return this.community.signedIn;
  }
  get hubAccountName(): string | null {
    return this.community.accountName;
  }
  get allFavoriteCommunityPresets(): CommunityPresetRemoteDto[] {
    return this.community.allFavoritePresets;
  }
  get staleLocalFavoriteCount(): number {
    return this.community.staleLocalFavoriteCount;
  }
  get sortedCommunityPresets(): CommunityPresetRemoteDto[] {
    return this.community.sortedPresets;
  }
  get communityTotalCount(): number {
    return this.community.totalCount;
  }
  get communityHasMore(): boolean {
    return this.community.hasMore;
  }
  get communityLoadingMore(): boolean {
    return this.community.loadingMore;
  }
  get linuxUsbPermission(): LinuxUsbPermissionStatusDto | null {
    return this.linuxUsb.permission;
  }
  set linuxUsbPermission(v: LinuxUsbPermissionStatusDto | null) {
    this.linuxUsb.permission = v;
  }
  get linuxUsbAuthorizing(): boolean {
    return this.linuxUsb.authorizing;
  }
  set linuxUsbAuthorizing(v: boolean) {
    this.linuxUsb.authorizing = v;
  }
  get debugRamSnapshot(): DebugRamSnapshotDto | null {
    return this.debug.ramSnapshot;
  }
  set debugRamSnapshot(v: DebugRamSnapshotDto | null) {
    this.debug.ramSnapshot = v;
  }
  get debugRegisters(): I2cRegisterSnapshot[] {
    return this.debug.registers;
  }
  set debugRegisters(v: I2cRegisterSnapshot[]) {
    this.debug.registers = v;
  }
  get debugAgentArmed(): boolean {
    return this.debug.debugAgentArmed;
  }

  refreshLinuxUsbPermission(): Promise<LinuxUsbPermissionStatusDto | null> {
    return this.linuxUsb.refreshPermission();
  }
  installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto | null> {
    return this.linuxUsb.installUdevRules();
  }
  clearCommunityAuthError(): void {
    this.community.clearAuthError();
  }
  isPresetFavorited(presetId: string): boolean {
    return this.community.isPresetFavorited(presetId);
  }
  setCommunityScope(scope: CommunityScope): void {
    this.community.setScope(scope);
  }
  setCommunitySort(sort: CommunitySortMode): void {
    this.community.setSort(sort);
  }
  setCommunityTag(tag: string | null): void {
    this.community.setTag(tag);
  }
  refreshFavoriteCommunityPresets(): Promise<CommunityPresetRemoteDto[]> {
    return this.community.refreshFavoritePresets();
  }
  pruneStaleLocalFavorites(): number {
    return this.community.pruneStaleLocalFavorites();
  }
  loadCommunityTags(): Promise<CommunityTagDto[]> {
    return this.community.loadTags();
  }
  loadCommunityState(query?: string): Promise<void> {
    return this.community.loadState(query);
  }
  refreshCommunityAll(options?: { force?: boolean }): Promise<void> {
    return this.community.refreshAll(options);
  }
  searchCommunityPresets(query?: string): Promise<void> {
    return this.community.searchPresets(query);
  }
  loadMoreCommunityPresets(): Promise<void> {
    return this.community.loadMorePresets();
  }
  loginCommunity(req: CommunityLoginRequest): Promise<boolean> {
    return this.community.login(req);
  }
  sendCommunityEmailCode(region: CommunityRegion, email: string): Promise<boolean> {
    return this.community.sendEmailCode(region, email);
  }
  registerCommunity(req: CommunityRegisterRequest): Promise<CommunityRegisterResultDto | null> {
    return this.community.register(req);
  }
  openCommunityWeb(region: CommunityRegion): Promise<string | null> {
    return this.community.openWeb(region);
  }
  logoutCommunity(): Promise<boolean> {
    return this.community.logout();
  }
  toggleCommunityLike(presetId: string): Promise<boolean> {
    return this.community.toggleLike(presetId);
  }
  toggleCommunityFavorite(presetId: string): Promise<boolean> {
    return this.community.toggleFavorite(presetId);
  }
  loadCommunityComments(presetId: string): Promise<CommunityCommentDto[]> {
    return this.community.loadComments(presetId);
  }
  postCommunityComment(presetId: string, content: string): Promise<CommunityCommentDto> {
    return this.community.postComment(presetId, content);
  }
  deleteMyCommunityPreset(presetId: string): Promise<boolean> {
    return this.community.deleteMyPreset(presetId);
  }
  publishCurrentPeqToCommunity(
    req: Omit<PublishPresetRequest, 'bands' | 'preGainDb'>,
    overridePayload?: { bands: PeqBand[]; preGainDb: number },
  ): Promise<CommunityPresetRemoteDto | null> {
    return this.community.publishCurrentPeq(req, overridePayload);
  }
  applyRemoteCommunityPreset(preset: CommunityPresetRemoteDto): Promise<boolean> {
    return this.community.applyRemotePreset(preset);
  }
  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot | null> {
    return this.debug.readAcmI2cRegister(busAddress, page, reg);
  }
  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot | null> {
    return this.debug.writeAcmI2cRegister(busAddress, page, reg, value);
  }
  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto | null> {
    return this.debug.readRamSnapshot();
  }
  refreshDebugAgentArmed(): Promise<boolean | null> {
    return this.debug.refreshDebugAgentArmed();
  }
  setDebugAgentArmed(armed: boolean): Promise<boolean | null> {
    return this.debug.setDebugAgentArmed(armed);
  }
}
