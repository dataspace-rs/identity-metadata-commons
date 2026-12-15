//! JSON-LD representation of the identity metadata, based on schema.org `Organization`.

use rust_iso3166::CountryCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::PartyId;

/// The JSON-LD context of the documents.
pub const SCHEMA_ORG_CONTEXT: &str = "https://schema.org";

/// Single-valued `@type` marker types, so that serde only accepts the expected type name.
macro_rules! type_marker {
  ($name:ident, $value:ident) => {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
    pub enum $name {
      #[default]
      $value,
    }
  };
}
type_marker!(OrganizationType, Organization);
type_marker!(PlaceType, Place);
type_marker!(PostalAddressType, PostalAddress);
type_marker!(GeoShapeType, GeoShape);

/// Identity metadata of an organization: a schema.org `Organization` as a JSON-LD document
/// compacted with the schema.org context. Unknown properties are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(
  feature = "utoipa",
  schema(
    as = Organization,
    example = json!({
      "@context": "https://schema.org",
      "@type": "Organization",
      "identifier": "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100554",
      "name": "ACME",
      "legalName": "ACME SAS",
      "logo": "https://acme.example/logo.png",
      "location": {
        "@type": "Place",
        "name": "Head office",
        "address": {"@type": "PostalAddress", "addressLocality": "Paris", "addressCountry": "FR"}
      },
      "areaServed": [
        {"@type": "GeoShape", "addressCountry": "FR"},
        {"@type": "GeoShape", "addressCountry": "BE"}
      ]
    })
  )
)]
pub struct OrganizationDocument {
  /// JSON-LD context: `https://schema.org` (required on input; omitted in `@graph` items).
  #[serde(rename = "@context", default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>, example = "https://schema.org"))]
  pub context: Option<Value>,
  /// IRI of the record, `<base>/organizations/<id>` where `id` is the UUID assigned by the
  /// server at registration; ignored on input.
  #[serde(rename = "@id", default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "utoipa", schema(read_only))]
  pub id: Option<String>,
  #[serde(rename = "@type")]
  pub kind: OrganizationType,
  /// OASIS ebCore Party Ids built on ISO 6523:
  /// `urn:oasis:names:tc:ebcore:partyid-type:iso6523:<ICD>:<organization id>`.
  /// The `identifier` property: one URN, or an array of at least one distinct URN; a single
  /// identifier is written as one URN.
  #[serde(
    rename = "identifier",
    with = "identifiers",
    default,
    skip_serializing_if = "Vec::is_empty"
  )]
  #[cfg_attr(feature = "utoipa", schema(schema_with = identifiers::schema))]
  pub identifiers: Vec<PartyId>,
  /// Common name of the organization.
  pub name: String,
  /// Official name of the organization.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub legal_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub location: Option<Location>,
  /// Absolute http(s) URL of the logo.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "utoipa", schema(format = "uri"))]
  pub logo: Option<String>,
  /// Countries where the organization is active.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub area_served: Vec<GeoShape>,
}

impl OrganizationDocument {
  /// A new document in the schema.org context, with the required properties; the identifier is
  /// validated by parsing it into a [`PartyId`]. More identifiers are added with
  /// [`with_identifier`](Self::with_identifier).
  pub fn new(identifier: PartyId, name: impl Into<String>) -> Self {
    Self {
      context: Some(Value::String(SCHEMA_ORG_CONTEXT.to_owned())),
      id: None,
      kind: OrganizationType::Organization,
      identifiers: vec![identifier],
      name: name.into(),
      legal_name: None,
      location: None,
      logo: None,
      area_served: vec![],
    }
  }

  /// Adds `identifier`, unless the document already has it.
  pub fn with_identifier(mut self, identifier: PartyId) -> Self {
    if !self.identifiers.contains(&identifier) {
      self.identifiers.push(identifier);
    }
    self
  }

  pub fn with_legal_name(mut self, legal_name: impl Into<String>) -> Self {
    self.legal_name = Some(legal_name.into());
    self
  }

  pub fn with_location(mut self, location: impl Into<Location>) -> Self {
    self.location = Some(location.into());
    self
  }

  pub fn with_logo(mut self, logo: impl Into<String>) -> Self {
    self.logo = Some(logo.into());
    self
  }

  pub fn with_area_served(mut self, area_served: impl IntoIterator<Item = GeoShape>) -> Self {
    self.area_served = area_served.into_iter().collect();
    self
  }

  /// The id of the organization, the last segment of its `@id` IRI.
  pub fn organization_id(&self) -> Option<Uuid> {
    let id = self.id.as_deref()?;
    Uuid::parse_str(id.trim_end_matches('/').rsplit('/').next()?).ok()
  }
}

/// (De)serialization of the `identifier` property: one Party Id or an array of them.
mod identifiers {
  use std::collections::HashSet;

  use serde::de::Error;
  use serde::{Deserializer, Serializer};
  use serde_with::formats::PreferOne;
  use serde_with::{DeserializeAs, OneOrMany, Same, SerializeAs};

  use crate::PartyId;

  type Format = OneOrMany<Same, PreferOne>;

  pub fn serialize<S: Serializer>(
    identifiers: &Vec<PartyId>,
    serializer: S,
  ) -> Result<S::Ok, S::Error> {
    Format::serialize_as(identifiers, serializer)
  }

  /// Each identifier is validated by [`PartyId`]; the list must be non-empty, without duplicates.
  pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<PartyId>, D::Error> {
    let identifiers: Vec<PartyId> = Format::deserialize_as(deserializer)?;
    if identifiers.is_empty() {
      return Err(D::Error::invalid_length(0, &"at least one identifier"));
    }
    let mut seen = HashSet::with_capacity(identifiers.len());
    if let Some(duplicate) = identifiers.iter().find(|id| !seen.insert(*id)) {
      return Err(D::Error::custom(format_args!(
        "duplicate identifier `{duplicate}`"
      )));
    }
    Ok(identifiers)
  }

  #[cfg(feature = "utoipa")]
  pub fn schema() -> utoipa::openapi::schema::Schema {
    use utoipa::openapi::schema::{ArrayBuilder, ObjectBuilder, OneOfBuilder, Type};
    let urn = || {
      ObjectBuilder::new()
        .schema_type(Type::String)
        .examples(["urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100554"])
    };
    OneOfBuilder::new()
      .item(urn())
      .item(
        ArrayBuilder::new()
          .items(urn())
          .min_items(Some(1))
          .unique_items(true),
      )
      .description(Some("One URN, or an array of distinct URNs."))
      .build()
      .into()
  }
}

/// schema.org `location`: `Text`, `Place` or `PostalAddress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(untagged)]
pub enum Location {
  Text(String),
  Place(Place),
  PostalAddress(PostalAddress),
}

impl From<String> for Location {
  fn from(text: String) -> Self {
    Self::Text(text)
  }
}

impl From<&str> for Location {
  fn from(text: &str) -> Self {
    Self::Text(text.to_owned())
  }
}

impl From<Place> for Location {
  fn from(place: Place) -> Self {
    Self::Place(place)
  }
}

impl From<PostalAddress> for Location {
  fn from(address: PostalAddress) -> Self {
    Self::PostalAddress(address)
  }
}

/// schema.org `Place`, with a `name` and/or an `address`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Place {
  #[serde(rename = "@type")]
  pub kind: PlaceType,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address: Option<Address>,
}

/// schema.org `address`: `Text` or `PostalAddress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(untagged)]
pub enum Address {
  Text(String),
  PostalAddress(PostalAddress),
}

impl From<String> for Address {
  fn from(text: String) -> Self {
    Self::Text(text)
  }
}

impl From<&str> for Address {
  fn from(text: &str) -> Self {
    Self::Text(text.to_owned())
  }
}

impl From<PostalAddress> for Address {
  fn from(address: PostalAddress) -> Self {
    Self::PostalAddress(address)
  }
}

/// schema.org `PostalAddress`, with at least one property.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostalAddress {
  #[serde(rename = "@type")]
  pub kind: PostalAddressType,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub street_address: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub post_office_box_number: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub postal_code: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address_locality: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address_region: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address_country: Option<String>,
}

impl PostalAddress {
  /// The properties of the address, by schema.org name.
  pub fn fields(&self) -> [(&'static str, &Option<String>); 6] {
    [
      ("streetAddress", &self.street_address),
      ("postOfficeBoxNumber", &self.post_office_box_number),
      ("postalCode", &self.postal_code),
      ("addressLocality", &self.address_locality),
      ("addressRegion", &self.address_region),
      ("addressCountry", &self.address_country),
    ]
  }

  /// The property of the address with the schema.org name `name`.
  pub fn field_mut(&mut self, name: &str) -> Option<&mut Option<String>> {
    Some(match name {
      "streetAddress" => &mut self.street_address,
      "postOfficeBoxNumber" => &mut self.post_office_box_number,
      "postalCode" => &mut self.postal_code,
      "addressLocality" => &mut self.address_locality,
      "addressRegion" => &mut self.address_region,
      "addressCountry" => &mut self.address_country,
      _ => return None,
    })
  }
}

/// schema.org `GeoShape` of a country, given by its `addressCountry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GeoShape {
  #[serde(rename = "@type")]
  pub kind: GeoShapeType,
  /// ISO 3166-1 country code: serialized as alpha-2, read from alpha-2 or alpha-3.
  #[cfg_attr(feature = "utoipa", schema(value_type = String, example = "FR"))]
  pub address_country: CountryCode,
}

impl GeoShape {
  pub fn country(code: CountryCode) -> Self {
    Self {
      kind: GeoShapeType::GeoShape,
      address_country: code,
    }
  }
}

/// The registered organizations, as a JSON-LD graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct OrganizationGraph {
  #[serde(rename = "@context")]
  #[cfg_attr(feature = "utoipa", schema(example = "https://schema.org"))]
  pub context: String,
  /// The organizations, without `@context`.
  #[serde(rename = "@graph")]
  pub graph: Vec<OrganizationDocument>,
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  #[test]
  fn serializes_organization() {
    let org = OrganizationDocument::new(
      "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100554"
        .parse()
        .unwrap(),
      "ACME",
    )
    .with_legal_name("ACME SAS")
    .with_location(Place {
      name: Some("Head office".into()),
      address: Some(
        PostalAddress {
          address_locality: Some("Paris".into()),
          address_country: Some("FR".into()),
          ..Default::default()
        }
        .into(),
      ),
      ..Default::default()
    })
    .with_area_served([
      GeoShape::country(rust_iso3166::CH),
      GeoShape::country(rust_iso3166::BE),
    ]);
    assert_eq!(
      serde_json::to_value(&org).unwrap(),
      json!({
        "@context": "https://schema.org",
        "@type": "Organization",
        "identifier": "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100554",
        "name": "ACME",
        "legalName": "ACME SAS",
        "location": {
          "@type": "Place",
          "name": "Head office",
          "address": {"@type": "PostalAddress", "addressLocality": "Paris", "addressCountry": "FR"}
        },
        "areaServed": [
          {"@type": "GeoShape", "addressCountry": "CH"},
          {"@type": "GeoShape", "addressCountry": "BE"}
        ]
      })
    );
  }

  #[test]
  fn deserializes_locations() {
    let location = |value| serde_json::from_value::<Location>(value).unwrap();
    assert_eq!(location(json!("Paris")), Location::Text("Paris".into()));
    assert!(matches!(
      location(json!({"@type": "PostalAddress", "postalCode": "75001"})),
      Location::PostalAddress(_)
    ));
    assert!(matches!(
      location(json!({"@type": "Place", "address": "Paris"})),
      Location::Place(Place {
        address: Some(Address::Text(_)),
        ..
      })
    ));
    assert!(serde_json::from_value::<Location>(json!({"@type": "City", "name": "Paris"})).is_err());
  }

  #[test]
  fn rejects_unknown_properties() {
    let doc = json!({
      "@context": "https://schema.org",
      "@type": "Organization",
      "identifier": "urn:x",
      "name": "ACME",
      "unknown": "x"
    });
    assert!(serde_json::from_value::<OrganizationDocument>(doc).is_err());
    let shape = |value| serde_json::from_value::<GeoShape>(value);
    assert!(shape(json!({"@type": "GeoShape", "addressCountry": "CH", "name": "x"})).is_err());
    assert!(shape(json!({"@type": "Place", "addressCountry": "CH"})).is_err());
    assert!(shape(json!({"@type": "GeoShape", "addressCountry": "XX"})).is_err());
  }

  #[test]
  fn reads_area_served_country_codes() {
    let shape = |value| serde_json::from_value::<GeoShape>(value).unwrap();
    assert_eq!(
      shape(json!({"@type": "GeoShape", "addressCountry": "CHE"})),
      GeoShape::country(rust_iso3166::CH)
    );
    assert_eq!(
      serde_json::to_value(GeoShape::country(rust_iso3166::CH)).unwrap(),
      json!({"@type": "GeoShape", "addressCountry": "CH"})
    );
  }

  #[test]
  fn reads_one_or_many_identifiers() {
    const SIREN: &str = "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100554";
    const SIRET: &str = "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0009:55210055400013";
    let doc = |identifier| {
      serde_json::from_value::<OrganizationDocument>(json!({
        "@context": "https://schema.org",
        "@type": "Organization",
        "identifier": identifier,
        "name": "ACME"
      }))
    };
    let one = doc(json!(SIREN)).unwrap();
    assert_eq!(one.identifiers, vec![SIREN.parse::<PartyId>().unwrap()]);
    assert_eq!(
      serde_json::to_value(&one).unwrap()["identifier"],
      json!(SIREN)
    );

    let many = doc(json!([SIREN, SIRET])).unwrap();
    assert_eq!(many.identifiers.len(), 2);
    assert_eq!(
      serde_json::to_value(&many).unwrap()["identifier"],
      json!([SIREN, SIRET])
    );
    assert_eq!(
      many,
      OrganizationDocument::new(SIREN.parse().unwrap(), "ACME")
        .with_identifier(SIRET.parse().unwrap())
        .with_identifier(SIREN.parse().unwrap())
    );

    assert!(doc(json!([])).is_err());
    assert!(doc(json!([SIREN, SIREN])).is_err());
    assert!(doc(json!("urn:x")).is_err());
    assert!(
      doc(json!([
        SIREN,
        "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100555"
      ]))
      .is_err()
    );
  }

  #[test]
  fn reads_organization_id() {
    let mut org = OrganizationDocument::new(
      "urn:oasis:names:tc:ebcore:partyid-type:iso6523:0002:552100554"
        .parse()
        .unwrap(),
      "ACME",
    );
    assert_eq!(org.organization_id(), None);
    org.id = Some("https://ims.example/organizations/6f1c2b9e-3d4a-4e8b-9c1f-2a7d5e8b4c3a".into());
    assert_eq!(
      org.organization_id(),
      Some(Uuid::parse_str("6f1c2b9e-3d4a-4e8b-9c1f-2a7d5e8b4c3a").unwrap())
    );
  }
}
