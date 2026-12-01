<?php
/**
 * The Tools → FleetPress page in wp-admin.
 *
 * @package FleetPress_Connector
 */

defined( 'ABSPATH' ) || exit;

/**
 * Admin page: connection status, pairing codes, connected apps, rescue status and the activity log.
 */
class FleetPress_Admin {

	const PAGE       = 'fleetpress';
	const CAPABILITY = 'manage_options';
	const NONCE      = 'fleetpress_admin';

	/**
	 * Hooks.
	 */
	public static function init() {
		add_action( 'admin_menu', array( __CLASS__, 'menu' ) );
		add_action( 'admin_post_fleetpress_admin', array( __CLASS__, 'handle' ) );
	}

	/**
	 * Adds the page under Tools.
	 */
	public static function menu() {
		add_management_page( __( 'FleetPress', 'fleetpress-connector' ), __( 'FleetPress', 'fleetpress-connector' ), self::CAPABILITY, self::PAGE, array( __CLASS__, 'render' ) );
	}

	/**
	 * The page's address.
	 *
	 * @param array $args Extra query arguments.
	 * @return string
	 */
	private static function url( array $args = array() ) {
		return add_query_arg( array_merge( array( 'page' => self::PAGE ), $args ), admin_url( 'tools.php' ) );
	}

	/**
	 * Handles the page's buttons. Every action needs the capability and a nonce.
	 */
	public static function handle() {
		if ( ! current_user_can( self::CAPABILITY ) ) {
			wp_die( esc_html__( 'You are not allowed to do this.', 'fleetpress-connector' ), '', array( 'response' => 403 ) );
		}
		check_admin_referer( self::NONCE );

		$do = isset( $_POST['fleetpress_do'] ) ? sanitize_key( wp_unslash( $_POST['fleetpress_do'] ) ) : '';
		switch ( $do ) {
			case 'create_code':
				// Waits for the next page load encrypted with a key from wp-config.php, so a
				// database leak alone does not reveal a usable code.
				set_transient( 'fleetpress_code_' . get_current_user_id(), FleetPress_Pairing::seal_code( FleetPress_Pairing::create_code( get_current_user_id() ), wp_salt( 'auth' ) ), FleetPress_Pairing::CODE_LIFETIME );
				break;
			case 'cancel_code':
				FleetPress_Pairing::cancel();
				delete_transient( 'fleetpress_code_' . get_current_user_id() );
				break;
			case 'revoke':
				$key_id = isset( $_POST['key_id'] ) ? sanitize_key( wp_unslash( $_POST['key_id'] ) ) : '';
				FleetPress_Pairing::revoke( $key_id );
				break;
			case 'file_access':
				update_option( FleetPress_Store::OPTION_FILE_ACCESS, empty( $_POST['enabled'] ) ? 0 : 1, false );
				FleetPress_Log::add( 'file_access', empty( $_POST['enabled'] ) ? __( 'AI file access switched off', 'fleetpress-connector' ) : __( 'AI file access switched on', 'fleetpress-connector' ) );
				break;
			case 'install_rescue':
				FleetPress_Rescue::install();
				break;
		}
		wp_safe_redirect( self::url() );
		exit;
	}

	/**
	 * Opens a form that posts one action.
	 *
	 * @param string $action The action name.
	 */
	private static function form_open( $action ) {
		printf( '<form method="post" action="%s" style="display:inline">', esc_url( admin_url( 'admin-post.php' ) ) );
		echo '<input type="hidden" name="action" value="fleetpress_admin" />';
		printf( '<input type="hidden" name="fleetpress_do" value="%s" />', esc_attr( $action ) );
		wp_nonce_field( self::NONCE );
	}

	/**
	 * Renders the page.
	 */
	public static function render() {
		if ( ! current_user_can( self::CAPABILITY ) ) {
			return;
		}
		$keys    = FleetPress_Store::keys();
		$pending = FleetPress_Pairing::pending();
		$code    = $pending ? FleetPress_Pairing::open_code( get_transient( 'fleetpress_code_' . get_current_user_id() ), wp_salt( 'auth' ) ) : null;
		$rescue  = FleetPress_Rescue::status();
		?>
		<div class="wrap">
			<h1><?php esc_html_e( 'FleetPress', 'fleetpress-connector' ); ?></h1>
			<p><?php esc_html_e( 'FleetPress is a desktop app that keeps this site updated and healthy. This plugin lets the app connect to the site securely.', 'fleetpress-connector' ); ?></p>

			<?php if ( ! FleetPress_Auth::transport_is_acceptable() ) : ?>
				<div class="notice notice-error inline"><p><?php esc_html_e( 'This site is not using HTTPS, so FleetPress cannot connect to it. Ask your host to switch on an SSL certificate.', 'fleetpress-connector' ); ?></p></div>
			<?php endif; ?>

			<h2><?php esc_html_e( 'Connect a FleetPress app', 'fleetpress-connector' ); ?></h2>
			<?php if ( $code ) : ?>
				<p><?php esc_html_e( 'Type this code into the FleetPress app:', 'fleetpress-connector' ); ?></p>
				<p>
					<code id="fleetpress-code" style="font-size:2em;letter-spacing:0.15em;padding:0.3em 0.6em;user-select:all"><?php echo esc_html( substr( $code, 0, 4 ) . '-' . substr( $code, 4 ) ); ?></code>
				</p>
				<p class="description">
					<?php
					/* translators: %s: a time of day. */
					printf( esc_html__( 'The code works once and stops working at %s.', 'fleetpress-connector' ), esc_html( wp_date( get_option( 'time_format' ), $pending['expires'] ) ) );
					?>
				</p>
				<?php self::form_open( 'cancel_code' ); ?>
				<?php submit_button( __( 'Cancel this code', 'fleetpress-connector' ), 'secondary', 'submit', false ); ?>
				</form>
			<?php else : ?>
				<?php if ( $pending ) : ?>
					<p><?php esc_html_e( 'A code is waiting to be used. For safety it was shown only once. Create a new one if you did not note it down.', 'fleetpress-connector' ); ?></p>
				<?php endif; ?>
				<?php self::form_open( 'create_code' ); ?>
				<?php submit_button( __( 'Connect a FleetPress app', 'fleetpress-connector' ), 'primary', 'submit', false ); ?>
				</form>
			<?php endif; ?>

			<h2><?php esc_html_e( 'Connected apps', 'fleetpress-connector' ); ?></h2>
			<?php if ( empty( $keys ) ) : ?>
				<p><?php esc_html_e( 'No app is connected yet.', 'fleetpress-connector' ); ?></p>
			<?php else : ?>
				<table class="widefat striped" style="max-width:900px">
					<thead>
						<tr>
							<th><?php esc_html_e( 'App', 'fleetpress-connector' ); ?></th>
							<th><?php esc_html_e( 'Connected by', 'fleetpress-connector' ); ?></th>
							<th><?php esc_html_e( 'Connected on', 'fleetpress-connector' ); ?></th>
							<th><?php esc_html_e( 'Last used', 'fleetpress-connector' ); ?></th>
							<th></th>
						</tr>
					</thead>
					<tbody>
						<?php foreach ( $keys as $key_id => $key ) : ?>
							<?php
							$user    = get_userdata( (int) $key['user_id'] );
							$allowed = $user && user_can( $user, FleetPress_Pairing::REQUIRED_CAPABILITY );
							?>
							<tr>
								<td><?php echo esc_html( $key['label'] ); ?></td>
								<td>
									<?php echo esc_html( $user ? $user->display_name : __( 'A deleted user', 'fleetpress-connector' ) ); ?>
									<?php if ( ! $allowed ) : ?>
										<br /><span style="color:#b32d2e"><?php esc_html_e( 'This user can no longer manage updates, so this app is blocked. Disconnect it and connect again.', 'fleetpress-connector' ); ?></span>
									<?php endif; ?>
								</td>
								<td><?php echo esc_html( wp_date( get_option( 'date_format' ), (int) $key['created'] ) ); ?></td>
								<td><?php echo esc_html( empty( $key['last_used'] ) ? __( 'Never', 'fleetpress-connector' ) : wp_date( get_option( 'date_format' ) . ' ' . get_option( 'time_format' ), (int) $key['last_used'] ) ); ?></td>
								<td>
									<?php self::form_open( 'revoke' ); ?>
									<input type="hidden" name="key_id" value="<?php echo esc_attr( $key_id ); ?>" />
									<?php submit_button( __( 'Disconnect', 'fleetpress-connector' ), 'delete small', 'submit', false ); ?>
									</form>
								</td>
							</tr>
						<?php endforeach; ?>
					</tbody>
				</table>
			<?php endif; ?>

			<h2><?php esc_html_e( 'Rescue', 'fleetpress-connector' ); ?></h2>
			<?php if ( $rescue['available'] ) : ?>
				<p><?php esc_html_e( 'Rescue is ready. If a plugin update ever breaks this site, FleetPress can switch that plugin off or put the old version back.', 'fleetpress-connector' ); ?></p>
			<?php else : ?>
				<p><strong><?php esc_html_e( 'Rescue is not available.', 'fleetpress-connector' ); ?></strong> <?php echo esc_html( $rescue['reason'] ); ?></p>
				<?php self::form_open( 'install_rescue' ); ?>
				<?php submit_button( __( 'Try again', 'fleetpress-connector' ), 'secondary', 'submit', false ); ?>
				</form>
			<?php endif; ?>

			<h2><?php esc_html_e( 'AI file access', 'fleetpress-connector' ); ?></h2>
			<p><?php esc_html_e( 'Lets the FleetPress AI assistant read and edit theme and plugin files on this site. It is off unless you switch it on, and wp-config.php is never readable.', 'fleetpress-connector' ); ?></p>
			<?php self::form_open( 'file_access' ); ?>
			<label>
				<input type="checkbox" name="enabled" value="1" <?php checked( (bool) get_option( FleetPress_Store::OPTION_FILE_ACCESS ) ); ?> />
				<?php esc_html_e( 'Allow AI file read and edit', 'fleetpress-connector' ); ?>
			</label>
			<?php submit_button( __( 'Save', 'fleetpress-connector' ), 'secondary small', 'submit', false ); ?>
			</form>

			<h2><?php esc_html_e( 'Activity', 'fleetpress-connector' ); ?></h2>
			<?php $entries = FleetPress_Log::entries(); ?>
			<?php if ( empty( $entries ) ) : ?>
				<p><?php esc_html_e( 'Nothing has happened yet.', 'fleetpress-connector' ); ?></p>
			<?php else : ?>
				<table class="widefat striped" style="max-width:900px">
					<tbody>
						<?php foreach ( $entries as $entry ) : ?>
							<tr>
								<td style="white-space:nowrap"><?php echo esc_html( wp_date( get_option( 'date_format' ) . ' ' . get_option( 'time_format' ), (int) $entry['time'] ) ); ?></td>
								<td><?php echo esc_html( $entry['message'] ); ?></td>
								<td><?php echo $entry['ok'] ? esc_html__( 'OK', 'fleetpress-connector' ) : esc_html__( 'Failed', 'fleetpress-connector' ); ?></td>
							</tr>
						<?php endforeach; ?>
					</tbody>
				</table>
			<?php endif; ?>
		</div>
		<?php
	}
}
