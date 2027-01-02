-- ==================== create tables ====================

-- Create table 'authors' (author)
CREATE TABLE `authors` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `name` varchar(50) NOT NULL,
    `nick` varchar(50) NOT NULL,
    `email` varchar(255)
);
CREATE UNIQUE INDEX `idx_authors_email` ON `authors` (`email`);

-- Create table 'notes' (note)
CREATE TABLE `notes` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `author` varchar(36) NOT NULL,
    `title` text NOT NULL,
    `slug` varchar(50),
    CONSTRAINT `fk_notes_author` FOREIGN KEY (`author`) REFERENCES `authors` (`id`) ON DELETE CASCADE
);
CREATE INDEX `idx_notes_author` ON `notes` (`author`);

-- ---------- Undo

-- Drop table 'notes' (note) with its rows
DROP TABLE `notes`;

-- Drop table 'authors' (author) with its rows
DROP TABLE `authors`;

-- ==================== rename a table, and use its name again ====================

-- Rename table 'authors' to 'people' (author)
ALTER TABLE `authors` RENAME TO `people`;

-- Create table 'authors' (company)
CREATE TABLE `authors` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `email` varchar(255) NOT NULL
);
CREATE UNIQUE INDEX `idx_authors_email_2` ON `authors` (`email`);

-- ---------- Undo

-- Drop table 'authors' (company) with its rows
DROP TABLE `authors`;

-- Rename table 'people' to 'authors' (author)
ALTER TABLE `people` RENAME TO `authors`;

-- ==================== rename a column ====================

-- Rename column 'author' of table 'notes' to 'author_id' (note.author)
ALTER TABLE `notes` RENAME COLUMN `author` TO `author_id`;

-- ---------- Undo

-- Rename column 'author_id' of table 'notes' to 'author' (note.author)
ALTER TABLE `notes` RENAME COLUMN `author_id` TO `author`;

-- ==================== swap two columns ====================

-- Rename column 'name' of table 'authors' to 'name_old' (author.name)
ALTER TABLE `authors` RENAME COLUMN `name` TO `name_old`;

-- Rename column 'nick' of table 'authors' to 'name' (author.nick)
ALTER TABLE `authors` RENAME COLUMN `nick` TO `name`;

-- Rename column 'name_old' of table 'authors' to 'nick' (author.name)
ALTER TABLE `authors` RENAME COLUMN `name_old` TO `nick`;

-- ---------- Undo

-- Rename column 'nick' of table 'authors' to 'name_old' (author.name)
ALTER TABLE `authors` RENAME COLUMN `nick` TO `name_old`;

-- Rename column 'name' of table 'authors' to 'nick' (author.nick)
ALTER TABLE `authors` RENAME COLUMN `name` TO `nick`;

-- Rename column 'name_old' of table 'authors' to 'name' (author.name)
ALTER TABLE `authors` RENAME COLUMN `name_old` TO `name`;

-- ==================== add columns ====================

-- Add column 'done' to table 'notes' (note.done), and fill existing rows with the default
ALTER TABLE `notes` ADD COLUMN `done` boolean;
UPDATE `notes` SET `done` = FALSE;

-- Add column 'code' to table 'notes' (note.code). It is required, but existing rows do not get a value
ALTER TABLE `notes` ADD COLUMN `code` varchar(255);
CREATE UNIQUE INDEX `idx_notes_code` ON `notes` (`code`);

-- ---------- Undo

-- Drop column 'code' of table 'notes' (note.code) with its values
DROP INDEX `idx_notes_code` ON `notes`;
ALTER TABLE `notes` DROP COLUMN `code`;

-- Drop column 'done' of table 'notes' (note.done) with its values
ALTER TABLE `notes` DROP COLUMN `done`;

-- ==================== add a reference ====================

-- Add column 'parent' to table 'notes' (note.parent)
ALTER TABLE `notes` ADD COLUMN `parent` varchar(36);
ALTER TABLE `notes` ADD CONSTRAINT `fk_notes_parent` FOREIGN KEY (`parent`) REFERENCES `notes` (`id`) ON DELETE SET NULL;

-- ---------- Undo

-- Drop column 'parent' of table 'notes' (note.parent) with its values
ALTER TABLE `notes` DROP CONSTRAINT `fk_notes_parent`;
ALTER TABLE `notes` DROP COLUMN `parent`;

-- ==================== create an index ====================

-- Create unique index over 'author', 'slug' of table 'notes'
CREATE UNIQUE INDEX `idx_notes_author_slug` ON `notes` (`author`, `slug`);

-- ---------- Undo

-- Drop index 'idx_notes_author_slug' of table 'notes'
ALTER TABLE `notes` DROP CONSTRAINT `fk_notes_author`;
DROP INDEX `idx_notes_author_slug` ON `notes`;
ALTER TABLE `notes` ADD CONSTRAINT `fk_notes_author` FOREIGN KEY (`author`) REFERENCES `authors` (`id`) ON DELETE CASCADE;

-- ==================== drop an index ====================

-- Drop index 'idx_notes_author' of table 'notes'
ALTER TABLE `notes` DROP CONSTRAINT `fk_notes_author`;
DROP INDEX `idx_notes_author` ON `notes`;
ALTER TABLE `notes` ADD CONSTRAINT `fk_notes_author` FOREIGN KEY (`author`) REFERENCES `authors` (`id`) ON DELETE CASCADE;

-- ---------- Undo

-- Create index over 'author' of table 'notes'
CREATE INDEX `idx_notes_author` ON `notes` (`author`);

-- ==================== move data ====================

-- Add column 'label' to table 'notes' (note.label), and fill existing rows with the default
ALTER TABLE `notes` ADD COLUMN `label` json;
UPDATE `notes` SET `label` = '{"text":"it''s"}';

-- Move data: fill-slugs
UPDATE `notes` SET `slug` = `title`;

-- ---------- Undo

-- Not undone: Move data: fill-slugs

-- Drop column 'label' of table 'notes' (note.label) with its values
ALTER TABLE `notes` DROP COLUMN `label`;

-- ==================== drop columns ====================

-- Drop column 'email' of table 'authors' (author.email) with its values
DROP INDEX `idx_authors_email` ON `authors`;
ALTER TABLE `authors` DROP COLUMN `email`;

-- Drop column 'author' of table 'notes' (note.author) with its values
ALTER TABLE `notes` DROP CONSTRAINT `fk_notes_author`;
DROP INDEX `idx_notes_author` ON `notes`;
ALTER TABLE `notes` DROP COLUMN `author`;

-- ---------- Undo

-- Add column 'author' to table 'notes' (note.author)
ALTER TABLE `notes` ADD COLUMN `author` varchar(36);
ALTER TABLE `notes` ADD CONSTRAINT `fk_notes_author` FOREIGN KEY (`author`) REFERENCES `authors` (`id`) ON DELETE CASCADE;
CREATE INDEX `idx_notes_author` ON `notes` (`author`);

-- Add column 'email' to table 'authors' (author.email)
ALTER TABLE `authors` ADD COLUMN `email` varchar(255);
CREATE UNIQUE INDEX `idx_authors_email` ON `authors` (`email`);

-- ==================== drop a table ====================

-- Drop table 'notes' (note) with its rows
DROP TABLE `notes`;

-- ---------- Undo

-- Create table 'notes' (note)
CREATE TABLE `notes` (
    `id` varchar(36) NOT NULL PRIMARY KEY,
    `author` varchar(36) NOT NULL,
    `slug` varchar(50),
    `title` text NOT NULL,
    CONSTRAINT `fk_notes_author` FOREIGN KEY (`author`) REFERENCES `authors` (`id`) ON DELETE CASCADE
);
CREATE INDEX `idx_notes_author` ON `notes` (`author`);

