-- Dev-only databases for the two FleetPress test sites.
CREATE DATABASE IF NOT EXISTS wp_ssh;
CREATE DATABASE IF NOT EXISTS wp_plugin;
CREATE USER IF NOT EXISTS 'wp'@'%' IDENTIFIED BY 'fleetpress-dev';
GRANT ALL PRIVILEGES ON wp_ssh.* TO 'wp'@'%';
GRANT ALL PRIVILEGES ON wp_plugin.* TO 'wp'@'%';
FLUSH PRIVILEGES;
