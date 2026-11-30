<?php
/**
 * Clearing caches after an update: WordPress's own, and the common cache plugins.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Cache flushing.
 */
class FleetPress_Cache {

	/**
	 * Clears every cache this site has that FleetPress knows how to clear.
	 * A cache plugin that is not installed is simply skipped.
	 *
	 * @return array{flushed: string[]} The caches that were cleared, by name.
	 */
	public static function flush() {
		$flushed = array();
		if ( wp_cache_flush() ) {
			$flushed[] = 'object_cache';
		}
		if ( function_exists( 'rocket_clean_domain' ) ) {
			rocket_clean_domain();
			$flushed[] = 'wp_rocket';
		}
		if ( has_action( 'litespeed_purge_all' ) || defined( 'LSCWP_V' ) ) {
			do_action( 'litespeed_purge_all' ); // phpcs:ignore WordPress.NamingConventions.PrefixAllGlobals.NonPrefixedHooknameFound -- LiteSpeed Cache's own hook.
			$flushed[] = 'litespeed';
		}
		if ( function_exists( 'w3tc_flush_all' ) ) {
			w3tc_flush_all();
			$flushed[] = 'w3_total_cache';
		}
		if ( function_exists( 'wp_cache_clear_cache' ) ) {
			wp_cache_clear_cache();
			$flushed[] = 'wp_super_cache';
		}
		if ( class_exists( 'autoptimizeCache' ) && is_callable( array( 'autoptimizeCache', 'clearall' ) ) ) {
			autoptimizeCache::clearall();
			$flushed[] = 'autoptimize';
		}
		if ( did_action( 'elementor/loaded' ) && class_exists( '\Elementor\Plugin' ) && isset( \Elementor\Plugin::$instance->files_manager ) ) {
			\Elementor\Plugin::$instance->files_manager->clear_cache();
			$flushed[] = 'elementor';
		}
		return array( 'flushed' => $flushed );
	}
}
