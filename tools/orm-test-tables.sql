CREATE TABLE IF NOT EXISTS `ThroughTestOwner` (
  `ID` int NOT NULL AUTO_INCREMENT,
  `ClassName` enum('App\\OrmTest\\ThroughTestOwner') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT 'App\\OrmTest\\ThroughTestOwner',
  `LastEdited` datetime DEFAULT NULL,
  `Created` datetime DEFAULT NULL,
  `Title` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  PRIMARY KEY (`ID`),
  KEY `ClassName` (`ClassName`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci
;
CREATE TABLE IF NOT EXISTS `ThroughTestItem` (
  `ID` int NOT NULL AUTO_INCREMENT,
  `ClassName` enum('App\\OrmTest\\ThroughTestItem') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT 'App\\OrmTest\\ThroughTestItem',
  `LastEdited` datetime DEFAULT NULL,
  `Created` datetime DEFAULT NULL,
  `Title` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL,
  PRIMARY KEY (`ID`),
  KEY `ClassName` (`ClassName`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci
;
CREATE TABLE IF NOT EXISTS `ThroughTestLink` (
  `ID` int NOT NULL AUTO_INCREMENT,
  `ClassName` enum('App\\OrmTest\\ThroughTestLink') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT 'App\\OrmTest\\ThroughTestLink',
  `LastEdited` datetime DEFAULT NULL,
  `Created` datetime DEFAULT NULL,
  `Sort` int NOT NULL DEFAULT '0',
  `OwnerID` int NOT NULL DEFAULT '0',
  `ItemID` int NOT NULL DEFAULT '0',
  PRIMARY KEY (`ID`),
  KEY `ClassName` (`ClassName`),
  KEY `OwnerID` (`OwnerID`),
  KEY `ItemID` (`ItemID`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci
;
