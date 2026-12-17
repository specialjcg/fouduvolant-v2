module View.DangerConfirm exposing (dangerAction, dangerModal)

import Html exposing (..)
import Html.Attributes exposing (class, style)
import Html.Events exposing (onClick)
import Types exposing (..)


dangerAction : Danger -> Msg
dangerAction danger =
    case danger of
        DeleteTournamentDanger tournament ->
            DeleteTournament tournament.id

        ResetTournamentDanger ->
            ResetTournament

        ResetBracketDanger ->
            ResetBracket

        ResetMatchDanger matchId ->
            ResetMatch matchId


type alias Wording =
    { title : String
    , body : List (Html Msg)
    , confirmLabel : String
    }


describe : Danger -> Wording
describe danger =
    case danger of
        DeleteTournamentDanger tournament ->
            { title = "Supprimer le tournoi ?"
            , body = [ strong [] [ text tournament.name ], text " sera effacé avec ses équipes et tous ses scores." ]
            , confirmLabel = "Supprimer"
            }

        ResetTournamentDanger ->
            { title = "Réinitialiser le tournoi ?"
            , body = [ text "Tous les matchs et tous les scores seront effacés ; le tournoi repart en préparation." ]
            , confirmLabel = "Tout réinitialiser"
            }

        ResetBracketDanger ->
            { title = "Réinitialiser le tableau final ?"
            , body = [ text "Le tableau et tous ses scores seront effacés ; le tournoi revient aux poules." ]
            , confirmLabel = "Réinitialiser le tableau"
            }

        ResetMatchDanger _ ->
            { title = "Réinitialiser ce match ?"
            , body = [ text "Son score sera effacé et les matchs suivants du tableau qui en dépendent seront remis à zéro." ]
            , confirmLabel = "Réinitialiser le match"
            }


dangerModal : Maybe Danger -> Html Msg
dangerModal maybeDanger =
    case maybeDanger of
        Nothing ->
            text ""

        Just danger ->
            let
                wording =
                    describe danger
            in
            div
                [ style "position" "fixed"
                , style "inset" "0"
                , style "background" "rgba(0,0,0,.5)"
                , style "display" "flex"
                , style "align-items" "center"
                , style "justify-content" "center"
                , style "z-index" "1000"
                ]
                [ div [ class "panel", style "max-width" "26rem" ]
                    [ h2 [] [ text wording.title ]
                    , p [] (wording.body ++ [ text " Impossible d'annuler." ])
                    , div [ class "row", style "justify-content" "flex-end" ]
                        [ button [ class "secondary", onClick CancelDanger ] [ text "Annuler" ]
                        , button [ class "danger", onClick ConfirmDanger ] [ text wording.confirmLabel ]
                        ]
                    ]
                ]
