<?php
/**
 * Plugin Name: FleetPress Dev Updates
 * Description: Dev fixture. Offers FP Breaker 2.0.0 as an available update, the way a premium plugin's own update server would.
 *
 * FP Breaker is not on wordpress.org, so without this WordPress would never list an
 * update for it. It is a must-use plugin so the offer still appears when WP-CLI runs
 * with `--skip-plugins`.
 *
 * @package FP_Breaker
 */

defined( 'ABSPATH' ) || exit;

/**
 * Answers WordPress's update check for plugins whose `Update URI` host is fleetpress.test.
 *
 * @param array|false $update      The update found so far.
 * @param array       $plugin_data Plugin headers.
 * @param string      $plugin_file Plugin file, relative to the plugins folder.
 * @return array|false
 */
function fp_dev_updates_offer( $update, $plugin_data, $plugin_file ) {
	if ( 'fp-breaker/fp-breaker.php' !== $plugin_file ) {
		return $update;
	}

	return array(
		'id'      => 'https://fleetpress.test/fp-breaker',
		'slug'    => 'fp-breaker',
		'version' => '2.0.0',
		'url'     => 'https://fleetpress.test/fp-breaker',
		// Served by this site itself, so the download works inside the container.
		'package' => content_url( 'uploads/fleetpress-fixtures/fp-breaker-2.0.zip' ),
	);
}
add_filter( 'update_plugins_fleetpress.test', 'fp_dev_updates_offer', 10, 3 );
