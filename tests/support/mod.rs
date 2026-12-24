//! Fixtures for the client tests: a fake deployment and handwritten requests standing in for
//! generated ones.

mod fake_server;

use std::marker::PhantomData;

use rust_convex::{
    ActionRequest, Decode, DecodeError, Encode, Field, Id, MutationRequest, ObjectDecoder,
    ObjectEncoder, QueryRequest, Request, Table, Value,
};

pub(crate) use fake_server::{CannedResponse, FakeServer, unused_url};

pub(crate) enum Trips {}

impl Table for Trips {
    const NAME: &'static str = "trips";
}

/// A query whose arguments cover every presence rule and the Int64 and bytes envelopes.
pub(crate) struct SearchTrips {
    pub(crate) trip_id: Id<Trips>,
    /// Optional: `None` leaves the key out.
    pub(crate) note: Option<String>,
    /// Required and nullable: `None` sends `null`.
    pub(crate) cursor: Option<String>,
    /// Optional and nullable.
    pub(crate) emoji: Field<Option<String>>,
    pub(crate) limit: i64,
    pub(crate) payload: Vec<u8>,
}

impl Encode for SearchTrips {
    fn encode(&self) -> Value {
        let mut object = ObjectEncoder::new();
        object.required("tripId", &self.trip_id);
        object.optional("note", self.note.as_ref());
        object.required("cursor", &self.cursor);
        object.field("emoji", &self.emoji);
        object.required("limit", &self.limit);
        object.required("payload", &self.payload);
        object.finish()
    }
}

impl Request for SearchTrips {
    const PATH: &'static str = "trips:search";
    type Output = TripSummary;
}

impl QueryRequest for SearchTrips {}

#[derive(Debug, PartialEq)]
pub(crate) struct TripSummary {
    pub(crate) id: Id<Trips>,
    pub(crate) title: String,
    pub(crate) visits: i64,
    pub(crate) rating: f64,
}

impl Decode for TripSummary {
    fn decode(value: Value) -> Result<Self, DecodeError> {
        let mut object = ObjectDecoder::new(value)?;
        Ok(Self {
            id: object.required("_id")?,
            title: object.required("title")?,
            visits: object.required("visits")?,
            rating: object.required("rating")?,
        })
    }
}

/// A mutation whose backend returns nothing.
pub(crate) struct SetTripStatus {
    pub(crate) trip_id: Id<Trips>,
    pub(crate) status: String,
}

impl Encode for SetTripStatus {
    fn encode(&self) -> Value {
        let mut object = ObjectEncoder::new();
        object.required("tripId", &self.trip_id);
        object.required("status", &self.status);
        object.finish()
    }
}

impl Request for SetTripStatus {
    const PATH: &'static str = "trips:setStatus";
    type Output = ();
}

impl MutationRequest for SetTripStatus {}

/// An action in a nested module that takes and returns a dynamic value.
pub(crate) struct Echo {
    pub(crate) value: Value,
}

impl Encode for Echo {
    fn encode(&self) -> Value {
        let mut object = ObjectEncoder::new();
        object.required("value", &self.value);
        object.finish()
    }
}

impl Request for Echo {
    const PATH: &'static str = "admin/tools:echo";
    type Output = Value;
}

impl ActionRequest for Echo {}

/// A query without arguments whose result decodes as `O`, for testing response handling.
pub(crate) struct Probe<O>(PhantomData<fn() -> O>);

impl<O> Probe<O> {
    pub(crate) fn new() -> Self {
        Self(PhantomData)
    }
}

impl<O> Encode for Probe<O> {
    fn encode(&self) -> Value {
        ObjectEncoder::new().finish()
    }
}

impl<O: Decode> Request for Probe<O> {
    const PATH: &'static str = "probe:get";
    type Output = O;
}

impl<O: Decode> QueryRequest for Probe<O> {}
