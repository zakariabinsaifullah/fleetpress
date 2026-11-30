<?php
/**
 * Installs and looks after the rescue helper, a tiny must-use plugin.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Rescue helper management.
 */
class FleetPress_Rescue {

	const FILE = 'fleetpress-rescue.php';

	/**
	 * Where the helper is installed.
	 *
	 * @return string
	 */
	public static function target() {
		return trailingslashit( WPMU_PLUGIN_DIR ) . self::FILE;
	}

	/**
	 * Keeps the helper in step with the connector after an update.
	 */
	public static function init() {
		$status = self::status();
		if ( $status['installed'] && ! $status['current'] ) {
			self::install();
		}
	}

	/**
	 * The version written in the installed helper, or null.
	 *
	 * @return string|null
	 */
	private static function installed_version() {
		$target = self::target();
		if ( ! is_readable( $target ) ) {
			return null;
		}
		$data = get_file_data( $target, array( 'version' => 'Version' ) );
		return (string) $data['version'];
	}

	/**
	 * Whether rescue is available, and why not if it is not.
	 *
	 * @return array{available: bool, installed: bool, current: bool, reason: string}
	 */
	public static function status() {
		$version   = self::installed_version();
		$installed = ( null !== $version );
		$current   = $installed && FLEETPRESS_CONNECTOR_VERSION === $version;
		$reason    = '';
		if ( ! $installed ) {
			$reason = __( 'WordPress could not write to the must-use plugins folder (wp-content/mu-plugins). Ask your host to make it writable, then try again.', 'fleetpress-connector' );
		} elseif ( ! $current ) {
			$reason = __( 'The rescue helper is out of date and could not be replaced. Ask your host to make wp-content/mu-plugins writable.', 'fleetpress-connector' );
		}
		return array(
			'available' => $current,
			'installed' => $installed,
			'current'   => $current,
			'reason'    => $reason,
		);
	}

	/**
	 * Copies the helper into the must-use plugins folder. Failing is not fatal:
	 * the connector works without rescue, and the admin page says so.
	 *
	 * @return bool
	 */
	public static function install() {
		$template = FLEETPRESS_CONNECTOR_DIR . 'rescue/' . self::FILE;
		if ( ! is_readable( $template ) || ( ! is_dir( WPMU_PLUGIN_DIR ) && ! wp_mkdir_p( WPMU_PLUGIN_DIR ) ) ) {
			return false;
		}
		// phpcs:disable WordPress.WP.AlternativeFunctions -- Small one-off file copy; WP_Filesystem may not be set up during activation.
		$code = (string) file_get_contents( $template );
		$code = str_replace(
			array( '0.0.0-template', "'__FLEETPRESS_CONNECTOR_DIR__'" ),
			// var_export() writes the folder path as a safe PHP string.
			array( FLEETPRESS_CONNECTOR_VERSION, var_export( FLEETPRESS_CONNECTOR_DIR, true ) ), // phpcs:ignore WordPress.PHP.DevelopmentFunctions.error_log_var_export
			$code
		);
		$written = false !== @file_put_contents( self::target(), $code ); // phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged
		// phpcs:enable
		return $written;
	}

	/**
	 * Removes the helper.
	 */
	public static function uninstall() {
		$target = trailingslashit( WPMU_PLUGIN_DIR ) . self::FILE;
		if ( is_file( $target ) ) {
			// phpcs:ignore WordPress.PHP.NoSilencedErrors.Discouraged, WordPress.WP.AlternativeFunctions.unlink_unlink -- A file this plugin created.
			@unlink( $target );
		}
	}
}
