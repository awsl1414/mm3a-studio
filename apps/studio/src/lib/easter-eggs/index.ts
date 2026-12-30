export { defaultEasterEggDirector, EasterEggDirector } from './director';
export {
  getPropArtwork,
  PROP_ARTWORK_CATALOG,
  type PropArtworkSpec,
  resolveArtworkPaint,
  type SvgGradientStop,
  type SvgLinearGradSpec,
  type SvgPrimitive,
  type SvgRadialGradSpec,
} from './prop-artwork';
export { EasterEggShowRegistry, easterEggShowRegistry } from './show-registry';
export {
  christmasShow,
  day1024Show,
  halloweenShow,
  nationalDayShow,
  newYearShow,
} from './shows/festivals-modern';
export {
  aprilFoolsShow,
  childrensDayShow,
  day520Show,
  laborDayShow,
  valentinesShow,
} from './shows/festivals-romantic-seasonal';
export {
  dragonBoatShow,
  lanternFestivalShow,
  midAutumnShow,
  qixiShow,
  springFestivalShow,
} from './shows/festivals-traditional';
export { badgeRippleShow, overdriveShow } from './shows/interactive-eggs';
export {
  createEmptyTheaterStage,
  type EasterEggShowPlugin,
  type FireworkShell,
  type InteractiveShowId,
  type LegacyDropKind,
  type PropArtworkId,
  type PropTrajectory,
  type ShowAct,
  type ShowCategory,
  type ShowId,
  type TheaterLaserBeam,
  type TheaterParticle,
  type TheaterPropSpec,
  type TheaterRipple,
  type TheaterSpriteBlitter,
  type TheaterSpriteKind,
  type TheaterStageState,
  type TheaterStepContext,
} from './types';
