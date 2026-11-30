<?php
/**
 * An upgrader "skin" that prints nothing and keeps the messages for the app.
 *
 * Loaded only after WordPress's own upgrader classes.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Quiet skin for WordPress's upgraders.
 */
class FleetPress_Upgrader_Skin extends WP_Upgrader_Skin {

	/**
	 * Messages collected during the upgrade.
	 *
	 * @var string[]
	 */
	public $messages = array();

	/**
	 * Errors collected during the upgrade.
	 *
	 * @var WP_Error[]
	 */
	public $errors = array();

	/**
	 * Never ask for filesystem credentials: that would print a form.
	 *
	 * @param bool|WP_Error $error                        Unused.
	 * @param string        $context                      Unused.
	 * @param bool          $allow_relaxed_file_ownership Unused.
	 * @return bool
	 */
	public function request_filesystem_credentials( $error = false, $context = '', $allow_relaxed_file_ownership = false ) {
		return 'direct' === get_filesystem_method();
	}

	/**
	 * Print nothing.
	 */
	public function header() {}

	/**
	 * Print nothing.
	 */
	public function footer() {}

	/**
	 * Collects a message instead of printing it.
	 *
	 * @param string $feedback Message or message key.
	 * @param mixed  ...$args  Values for the message.
	 */
	public function feedback( $feedback, ...$args ) {
		if ( isset( $this->upgrader->strings[ $feedback ] ) ) {
			$feedback = $this->upgrader->strings[ $feedback ];
		}
		if ( $args && false !== strpos( $feedback, '%' ) ) {
			$feedback = vsprintf( $feedback, array_map( 'strval', $args ) );
		}
		$feedback = trim( wp_strip_all_tags( (string) $feedback ) );
		if ( '' !== $feedback ) {
			$this->messages[] = $feedback;
		}
	}

	/**
	 * Collects an error instead of printing it.
	 *
	 * @param string|WP_Error $errors Error.
	 */
	public function error( $errors ) {
		if ( is_string( $errors ) ) {
			$errors = new WP_Error( 'fleetpress_upgrader', isset( $this->upgrader->strings[ $errors ] ) ? $this->upgrader->strings[ $errors ] : $errors );
		}
		if ( is_wp_error( $errors ) ) {
			$this->errors[] = $errors;
			foreach ( $errors->get_error_messages() as $message ) {
				$this->messages[] = trim( wp_strip_all_tags( $message ) );
			}
		}
	}

	/**
	 * Everything that was said, as one block of text.
	 *
	 * @return string
	 */
	public function detail() {
		return implode( "\n", $this->messages );
	}
}
