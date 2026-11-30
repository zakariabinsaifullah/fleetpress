<?php
/**
 * The activity log: the last 100 things FleetPress did on this site.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Activity log shown on the admin page.
 */
class FleetPress_Log {

	const MAX_ENTRIES = 100;

	/**
	 * Adds an entry. Never put secrets in the message.
	 *
	 * @param string $action  Short machine name, such as `pair` or `update_plugin`.
	 * @param string $message Plain description of what happened.
	 * @param bool   $ok      Whether it succeeded.
	 */
	public static function add( $action, $message, $ok = true ) {
		$entries = self::entries();
		array_unshift(
			$entries,
			array(
				'time'    => time(),
				'action'  => sanitize_key( $action ),
				'message' => wp_strip_all_tags( (string) $message ),
				'ok'      => (bool) $ok,
			)
		);
		update_option( FleetPress_Store::OPTION_LOG, array_slice( $entries, 0, self::MAX_ENTRIES ), false );
	}

	/**
	 * The entries, newest first.
	 *
	 * @return array[]
	 */
	public static function entries() {
		$entries = get_option( FleetPress_Store::OPTION_LOG, array() );
		return is_array( $entries ) ? $entries : array();
	}
}
