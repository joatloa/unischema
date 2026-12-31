-- ==================== create tables ====================

-- Create table 'users' (user)
CREATE TABLE `users` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `name` varchar(100) NOT NULL,
    `nick` varchar(100) NOT NULL,
    `email` varchar(255)
);
CREATE UNIQUE INDEX `idx_users_email` ON `users` (`email`);

-- Create table 'posts' (post)
CREATE TABLE `posts` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `author` varchar(36) NOT NULL,
    `title` text NOT NULL,
    `slug` varchar(50) NOT NULL,
    CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE
);
CREATE INDEX `idx_posts_author` ON `posts` (`author`);

-- ---------- Undo

-- Drop table 'posts' (post) with its rows
DROP TABLE `posts`;

-- Drop table 'users' (user) with its rows
DROP TABLE `users`;

-- ==================== rename a table ====================

-- Rename table 'users' to 'people' (user)
ALTER TABLE `users` RENAME TO `people`;

-- ---------- Undo

-- Rename table 'people' to 'users' (user)
ALTER TABLE `people` RENAME TO `users`;

-- ==================== rename a table in case only ====================

-- Rename table 'users' to 'users_old' (user)
ALTER TABLE `users` RENAME TO `users_old`;

-- Rename table 'users_old' to 'Users' (user)
ALTER TABLE `users_old` RENAME TO `Users`;

-- ---------- Undo

-- Rename table 'Users' to 'users_old' (user)
ALTER TABLE `Users` RENAME TO `users_old`;

-- Rename table 'users_old' to 'users' (user)
ALTER TABLE `users_old` RENAME TO `users`;

-- ==================== rename a column ====================

-- Rename column 'id' of table 'users' to 'user_id' (user.id)
ALTER TABLE `users` RENAME COLUMN `id` TO `user_id`;

-- Rename column 'email' of table 'users' to 'email_address' (user.email)
ALTER TABLE `users` RENAME COLUMN `email` TO `email_address`;

-- Rename column 'author' of table 'posts' to 'author_id' (post.author)
ALTER TABLE `posts` RENAME COLUMN `author` TO `author_id`;

-- ---------- Undo

-- Rename column 'author_id' of table 'posts' to 'author' (post.author)
ALTER TABLE `posts` RENAME COLUMN `author_id` TO `author`;

-- Rename column 'email_address' of table 'users' to 'email' (user.email)
ALTER TABLE `users` RENAME COLUMN `email_address` TO `email`;

-- Rename column 'user_id' of table 'users' to 'id' (user.id)
ALTER TABLE `users` RENAME COLUMN `user_id` TO `id`;

-- ==================== swap two columns ====================

-- Rename column 'name' of table 'users' to 'name_old' (user.name)
ALTER TABLE `users` RENAME COLUMN `name` TO `name_old`;

-- Rename column 'nick' of table 'users' to 'name' (user.nick)
ALTER TABLE `users` RENAME COLUMN `nick` TO `name`;

-- Rename column 'name_old' of table 'users' to 'nick' (user.name)
ALTER TABLE `users` RENAME COLUMN `name_old` TO `nick`;

-- ---------- Undo

-- Rename column 'nick' of table 'users' to 'name_old' (user.name)
ALTER TABLE `users` RENAME COLUMN `nick` TO `name_old`;

-- Rename column 'name' of table 'users' to 'nick' (user.nick)
ALTER TABLE `users` RENAME COLUMN `name` TO `nick`;

-- Rename column 'name_old' of table 'users' to 'name' (user.name)
ALTER TABLE `users` RENAME COLUMN `name_old` TO `name`;

-- ==================== swap two tables ====================

-- Rename table 'users' to 'users_old' (user)
ALTER TABLE `users` RENAME TO `users_old`;

-- Rename table 'posts' to 'users' (post)
ALTER TABLE `posts` RENAME TO `users`;

-- Rename table 'users_old' to 'posts' (user)
ALTER TABLE `users_old` RENAME TO `posts`;

-- ---------- Undo

-- Rename table 'posts' to 'users_old' (user)
ALTER TABLE `posts` RENAME TO `users_old`;

-- Rename table 'users' to 'posts' (post)
ALTER TABLE `users` RENAME TO `posts`;

-- Rename table 'users_old' to 'users' (user)
ALTER TABLE `users_old` RENAME TO `users`;

-- ==================== create a table with the old name of another ====================

-- Rename table 'users' to 'people' (user)
ALTER TABLE `users` RENAME TO `people`;

-- Create table 'users' (contact)
CREATE TABLE `users` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `email` varchar(255) NOT NULL
);
CREATE UNIQUE INDEX `idx_users_email_2` ON `users` (`email`);

-- ---------- Undo

-- Drop table 'users' (contact) with its rows
DROP TABLE `users`;

-- Rename table 'people' to 'users' (user)
ALTER TABLE `people` RENAME TO `users`;

-- ==================== add columns ====================

-- Add column 'bio' to table 'users' (user.bio)
ALTER TABLE `users` ADD COLUMN `bio` text;

-- Add column 'code' to table 'users' (user.code). It is required, but existing rows do not get a value
ALTER TABLE `users` ADD COLUMN `code` varchar(255);
CREATE UNIQUE INDEX `idx_users_code` ON `users` (`code`);

-- ---------- Undo

-- Drop column 'code' of table 'users' (user.code) with its values
DROP INDEX `idx_users_code` ON `users`;
ALTER TABLE `users` DROP COLUMN `code`;

-- Drop column 'bio' of table 'users' (user.bio) with its values
ALTER TABLE `users` DROP COLUMN `bio`;

-- ==================== add columns with a default ====================

-- Add column 'newString' to table 'users' (user.newString), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newString` text;
UPDATE `users` SET `newString` = 'it''s \\ {a}';

-- Add column 'newInteger' to table 'users' (user.newInteger), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newInteger` bigint;
UPDATE `users` SET `newInteger` = -5;

-- Add column 'newFloat' to table 'users' (user.newFloat), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newFloat` double;
UPDATE `users` SET `newFloat` = 1.5;

-- Add column 'newBoolean' to table 'users' (user.newBoolean), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newBoolean` boolean;
UPDATE `users` SET `newBoolean` = TRUE;

-- Add column 'newDateTime' to table 'users' (user.newDateTime), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newDateTime` datetime(6);
UPDATE `users` SET `newDateTime` = '2026-01-02 02:04:05.123456';

-- Add column 'newJson' to table 'users' (user.newJson), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newJson` json;
UPDATE `users` SET `newJson` = '{"text":"it''s \\"\\\\\\""}';

-- Add column 'newBytes' to table 'users' (user.newBytes), and fill existing rows with the default
ALTER TABLE `users` ADD COLUMN `newBytes` longblob;
UPDATE `users` SET `newBytes` = X'00ff';

-- ---------- Undo

-- Drop column 'newBytes' of table 'users' (user.newBytes) with its values
ALTER TABLE `users` DROP COLUMN `newBytes`;

-- Drop column 'newJson' of table 'users' (user.newJson) with its values
ALTER TABLE `users` DROP COLUMN `newJson`;

-- Drop column 'newDateTime' of table 'users' (user.newDateTime) with its values
ALTER TABLE `users` DROP COLUMN `newDateTime`;

-- Drop column 'newBoolean' of table 'users' (user.newBoolean) with its values
ALTER TABLE `users` DROP COLUMN `newBoolean`;

-- Drop column 'newFloat' of table 'users' (user.newFloat) with its values
ALTER TABLE `users` DROP COLUMN `newFloat`;

-- Drop column 'newInteger' of table 'users' (user.newInteger) with its values
ALTER TABLE `users` DROP COLUMN `newInteger`;

-- Drop column 'newString' of table 'users' (user.newString) with its values
ALTER TABLE `users` DROP COLUMN `newString`;

-- ==================== add columns with a reference ====================

-- Add column 'editor' to table 'posts' (post.editor). It is required, but existing rows do not get a value
ALTER TABLE `posts` ADD COLUMN `editor` varchar(36);
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_editor` FOREIGN KEY (`editor`) REFERENCES `users` (`id`) ON DELETE CASCADE;
CREATE INDEX `idx_posts_editor` ON `posts` (`editor`);

-- Add column 'parent' to table 'posts' (post.parent)
ALTER TABLE `posts` ADD COLUMN `parent` varchar(36);
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_parent` FOREIGN KEY (`parent`) REFERENCES `posts` (`id`) ON DELETE SET NULL;

-- Add column 'owner' to table 'posts' (post.owner)
ALTER TABLE `posts` ADD COLUMN `owner` varchar(36);
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_owner` FOREIGN KEY (`owner`) REFERENCES `users` (`id`) ON DELETE RESTRICT;

-- ---------- Undo

-- Drop column 'owner' of table 'posts' (post.owner) with its values
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_owner`;
ALTER TABLE `posts` DROP COLUMN `owner`;

-- Drop column 'parent' of table 'posts' (post.parent) with its values
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_parent`;
ALTER TABLE `posts` DROP COLUMN `parent`;

-- Drop column 'editor' of table 'posts' (post.editor) with its values
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_editor`;
DROP INDEX `idx_posts_editor` ON `posts`;
ALTER TABLE `posts` DROP COLUMN `editor`;

-- ==================== create indexes ====================

-- Create unique index over 'author', 'slug' of table 'posts'
CREATE UNIQUE INDEX `idx_posts_author_slug` ON `posts` (`author`, `slug`);

-- Create index over 'slug', 'id' of table 'posts'
CREATE INDEX `idx_posts_slug_id` ON `posts` (`slug`, `id`);

-- ---------- Undo

-- Drop index 'idx_posts_slug_id' of table 'posts'
DROP INDEX `idx_posts_slug_id` ON `posts`;

-- Drop index 'idx_posts_author_slug' of table 'posts'
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_author`;
DROP INDEX `idx_posts_author_slug` ON `posts`;
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE;

-- ==================== drop an index ====================

-- Drop index 'idx_posts_author' of table 'posts'
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_author`;
DROP INDEX `idx_posts_author` ON `posts`;
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE;

-- ---------- Undo

-- Create index over 'author' of table 'posts'
CREATE INDEX `idx_posts_author` ON `posts` (`author`);

-- ==================== make an index unique ====================

-- Drop index 'idx_posts_author' of table 'posts'
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_author`;
DROP INDEX `idx_posts_author` ON `posts`;
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE;

-- Create unique index over 'author' of table 'posts'
CREATE UNIQUE INDEX `idx_posts_author` ON `posts` (`author`);

-- ---------- Undo

-- Drop index 'idx_posts_author' of table 'posts'
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_author`;
DROP INDEX `idx_posts_author` ON `posts`;
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE;

-- Create index over 'author' of table 'posts'
CREATE INDEX `idx_posts_author` ON `posts` (`author`);

-- ==================== move data ====================

-- Add column 'label' to table 'users' (user.label)
ALTER TABLE `users` ADD COLUMN `label` text;

-- Move data: user/label
UPDATE `users` SET `label` = `name`;

-- ---------- Undo

-- Not undone: Move data: user/label

-- Drop column 'label' of table 'users' (user.label) with its values
ALTER TABLE `users` DROP COLUMN `label`;

-- ==================== drop columns ====================

-- Drop column 'email' of table 'users' (user.email) with its values
DROP INDEX `idx_users_email` ON `users`;
ALTER TABLE `users` DROP COLUMN `email`;

-- Drop index 'idx_posts_author_slug' of table 'posts'
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_author`;
DROP INDEX `idx_posts_author_slug` ON `posts`;
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE;

-- Drop column 'author' of table 'posts' (post.author) with its values
ALTER TABLE `posts` DROP CONSTRAINT `fk_posts_author`;
DROP INDEX `idx_posts_author` ON `posts`;
ALTER TABLE `posts` DROP COLUMN `author`;

-- ---------- Undo

-- Add column 'author' to table 'posts' (post.author)
ALTER TABLE `posts` ADD COLUMN `author` varchar(36);
ALTER TABLE `posts` ADD CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE;
CREATE INDEX `idx_posts_author` ON `posts` (`author`);

-- Create unique index over 'author', 'slug' of table 'posts'
CREATE UNIQUE INDEX `idx_posts_author_slug` ON `posts` (`author`, `slug`);

-- Add column 'email' to table 'users' (user.email)
ALTER TABLE `users` ADD COLUMN `email` varchar(255);
CREATE UNIQUE INDEX `idx_users_email` ON `users` (`email`);

-- ==================== drop a table ====================

-- Drop table 'posts' (post) with its rows
DROP TABLE `posts`;

-- ---------- Undo

-- Create table 'posts' (post)
CREATE TABLE `posts` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `author` varchar(36) NOT NULL,
    `slug` varchar(50) NOT NULL,
    `title` text NOT NULL,
    CONSTRAINT `fk_posts_author` FOREIGN KEY (`author`) REFERENCES `users` (`id`) ON DELETE CASCADE
);
CREATE INDEX `idx_posts_author` ON `posts` (`author`);

